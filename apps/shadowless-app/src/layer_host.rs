//! Layer-shell presentation host (Linux/Wayland, feature `layer`): the SAME Slint UI shown on a wlr-layer-shell
//! OVERLAY surface (all four edges anchored, exclusive keyboard, scope `shadowless-overlay`), like the legacy Qt
//! dashboard, instead of a desktop window. Rendering is EGL + femtovg so the libmpv GL path stays unchanged.
//! The surface exists only while the window is visible; closing it returns keyboard focus to the previous client.
use glutin::config::{Api, Config, ConfigSurfaceTypes, ConfigTemplateBuilder};
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, Version};
use glutin::display::{Display, DisplayApiPreference, GlDisplay};
use glutin::prelude::*;
use glutin::surface::{PbufferSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
use slint::platform::femtovg_renderer::{FemtoVGRenderer, OpenGLInterface};
use slint::EventLoopError;
use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, LogicalSize, PhysicalSize, SharedString};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer, delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers}, pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer}, Capability, SeatHandler, SeatState},
    shm::{Shm, ShmHandler},
    shell::{wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure}, WaylandSurface},
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::CStr;
use std::num::NonZeroU32;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use wayland_client::{globals::registry_queue_init, protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface}, Connection, EventQueue, Proxy as _, QueueHandle};

type Job = Box<dyn FnOnce() + Send>;

/// Callbacks into the UI layer. `escape` is asked before Escape closes the overlay (true = the UI used the key, e.g.
/// leaving the editor); `hidden` runs after the overlay surface was destroyed for any reason (Escape, close button,
/// compositor).
pub enum EscapeAction { /// Nothing to close or navigate: hide the overlay.
    Hide, /// A UI element wants the key itself (popup, dialog, fullscreen).
    Forward, /// Already handled by the navigation contract (dialog shown, navigated home).
    Handled }

#[derive(Default)]
pub struct Hooks {
    pub escape: RefCell<Option<Box<dyn Fn() -> EscapeAction>>>,
    pub hidden: RefCell<Option<Box<dyn Fn()>>>,
    pub unmapped: RefCell<Option<Box<dyn FnOnce()>>>,
    pub rebinding: RefCell<Option<Box<dyn Fn() -> bool>>>,
}

/// The EGL context lives as long as the process (femtovg keeps GPU resources in it). A 1x1 pbuffer keeps it current
/// while no overlay surface exists; the window surface is created and destroyed with the layer surface.
struct GlSlot {
    display: Display,
    config: Config,
    context: PossiblyCurrentContext,
    pbuffer: Surface<PbufferSurface>,
    window: RefCell<Option<Surface<WindowSurface>>>,
}

struct Gl(Rc<GlSlot>);
unsafe impl OpenGLInterface for Gl {
    fn ensure_current(&self) -> Result<(), Box<dyn std::error::Error + Sync + Send>> {
        match self.0.window.borrow().as_ref() {
            Some(surface) => self.0.context.make_current(surface)?,
            None => self.0.context.make_current(&self.0.pbuffer)?,
        }
        Ok(())
    }
    fn swap_buffers(&self) -> Result<(), Box<dyn std::error::Error + Sync + Send>> {
        if let Some(surface) = self.0.window.borrow().as_ref() { surface.swap_buffers(&self.0.context)?; }
        Ok(())
    }
    fn resize(&self, width: NonZeroU32, height: NonZeroU32) -> Result<(), Box<dyn std::error::Error + Sync + Send>> {
        if let Some(surface) = self.0.window.borrow().as_ref() { surface.resize(&self.0.context, width, height); }
        Ok(())
    }
    fn get_proc_address(&self, name: &CStr) -> *const std::ffi::c_void { self.0.display.get_proc_address(name) }
}

fn gl_init(display_ptr: *mut std::ffi::c_void) -> Result<GlSlot, String> {
    let handle = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(NonNull::new(display_ptr).ok_or("no wl_display")?));
    let display = unsafe { Display::new(handle, DisplayApiPreference::Egl) }.map_err(|e| format!("EGL display: {e}"))?;
    let template = ConfigTemplateBuilder::new().with_alpha_size(8).with_api(Api::GLES2 | Api::OPENGL)
        .with_surface_type(ConfigSurfaceTypes::WINDOW | ConfigSurfaceTypes::PBUFFER).build();
    let config = unsafe { display.find_configs(template) }.map_err(|e| format!("EGL config: {e}"))?
        .next().ok_or("no EGL config")?;
    let opengl = ContextAttributesBuilder::new().with_context_api(ContextApi::OpenGl(None)).build(None);
    let gles = ContextAttributesBuilder::new().with_context_api(ContextApi::Gles(Some(Version::new(2, 0)))).build(None);
    let context = unsafe { display.create_context(&config, &opengl).or_else(|_| display.create_context(&config, &gles)) }
        .map_err(|e| format!("EGL context: {e}"))?;
    let one = NonZeroU32::new(1).unwrap();
    let pbuffer = unsafe { display.create_pbuffer_surface(&config, &SurfaceAttributesBuilder::<PbufferSurface>::new().build(one, one)) }
        .map_err(|e| format!("EGL pbuffer: {e}"))?;
    let context = context.make_current(&pbuffer).map_err(|e| format!("make_current: {e}"))?;
    Ok(GlSlot { display, config, context, pbuffer, window: RefCell::new(None) })
}

struct LayerWindow {
    window: slint::Window,
    renderer: FemtoVGRenderer,
    size: Cell<PhysicalSize>,
    visible: Cell<bool>,
    redraw: Cell<bool>,
}
impl WindowAdapter for LayerWindow {
    fn window(&self) -> &slint::Window { &self.window }
    fn size(&self) -> PhysicalSize { self.size.get() }
    fn set_size(&self, size: slint::WindowSize) { self.size.set(size.to_physical(self.window.scale_factor())); }
    fn renderer(&self) -> &dyn slint::platform::Renderer { &self.renderer }
    fn set_visible(&self, visible: bool) -> Result<(), slint::PlatformError> {
        self.visible.set(visible);
        self.redraw.set(true);
        Ok(())
    }
    fn request_redraw(&self) { self.redraw.set(true); }
}

struct Wake { fd: OwnedFd, queue: Mutex<VecDeque<Job>>, quit: AtomicBool }
impl Wake {
    fn kick(&self) { let one = 1u64.to_ne_bytes(); unsafe { libc::write(self.fd.as_raw_fd(), one.as_ptr().cast(), 8) }; }
}
struct LoopProxy(Arc<Wake>);
impl EventLoopProxy for LoopProxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> { self.0.quit.store(true, Ordering::SeqCst); self.0.kick(); Ok(()) }
    fn invoke_from_event_loop(&self, job: Job) -> Result<(), EventLoopError> {
        self.0.queue.lock().unwrap_or_else(|e| e.into_inner()).push_back(job);
        self.0.kick();
        Ok(())
    }
}

struct App {
    modifiers: Modifiers,
    registry: RegistryState, seat: SeatState, output: OutputState, compositor: CompositorState, layer_shell: LayerShell, shm: Shm,
    conn: Connection, gl: Rc<GlSlot>,
    win: Rc<RefCell<Option<Rc<LayerWindow>>>>,
    layer: Option<LayerSurface>, configured: bool, scale: i32, logical: (u32, u32),
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// The pointer WITH its cursor theme: a layer surface must set its own cursor image on every pointer enter, or the
    /// compositor keeps whatever the previous client (a game that hid its cursor, for example) left behind.
    pointer: Option<ThemedPointer>,
    hooks: Rc<Hooks>, exit: bool,
}

fn slint_key(e: &KeyEvent) -> Option<SharedString> {
    use slint::platform::Key;
    let sym = e.keysym.raw();
    if (Keysym::F1.raw()..=Keysym::F24.raw()).contains(&sym) {
        return char::from_u32(char::from(Key::F1) as u32 + sym - Keysym::F1.raw())
            .map(|c| c.to_string().into());
    }
    let s: &str = match e.keysym {
        Keysym::Escape => "\u{1b}", Keysym::Return | Keysym::KP_Enter => "\n", Keysym::Tab => "\t", Keysym::BackSpace => "\u{8}",
        Keysym::Delete => "\u{7f}", Keysym::Up => "\u{f700}", Keysym::Down => "\u{f701}", Keysym::Left => "\u{f702}", Keysym::Right => "\u{f703}",
        Keysym::Home => "\u{f729}", Keysym::End => "\u{f72b}", Keysym::Page_Up => "\u{f72c}", Keysym::Page_Down => "\u{f72d}",
        Keysym::Pause => return Some(Key::Pause.into()),
        Keysym::Print => return Some(Key::SysReq.into()),
        _ => return e.utf8.as_deref().filter(|t| !t.is_empty()).map(SharedString::from),
    };
    Some(s.into())
}

fn is_modifier(key: Keysym) -> bool {
    matches!(key, Keysym::Control_L | Keysym::Control_R | Keysym::Shift_L | Keysym::Shift_R
        | Keysym::Alt_L | Keysym::Alt_R | Keysym::Meta_L | Keysym::Meta_R
        | Keysym::Super_L | Keysym::Super_R | Keysym::ISO_Level3_Shift)
}

fn modifier_events(previous: Modifiers, next: Modifiers) -> impl Iterator<Item = WindowEvent> {
    use slint::platform::Key;
    [
        (previous.ctrl, next.ctrl, Key::Control),
        (previous.alt, next.alt, Key::Alt),
        (previous.shift, next.shift, Key::Shift),
        (previous.logo, next.logo, Key::Meta),
    ].into_iter().filter(|(old, new, _)| old != new).map(|(_, pressed, key)| {
        let text = key.into();
        if pressed { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::Key;

    #[test]
    fn function_keys_reach_slint_without_utf8() {
        let keys = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12];
        for (offset, key) in keys.into_iter().enumerate() {
            let keysym = Keysym::new(Keysym::F1.raw() + offset as u32);
            let event = KeyEvent { time: 0, raw_code: 0, keysym, utf8: None };
            assert_eq!(slint_key(&event), Some(key.into()), "{key:?}");
        }
    }

    #[test]
    fn wayland_modifier_state_sends_presses_and_releases() {
        let none = Modifiers::default();
        let held = Modifiers { ctrl: true, alt: true, shift: true, ..none };
        let pressed: Vec<_> = modifier_events(none, held).map(|event| match event {
            WindowEvent::KeyPressed { text } => text,
            _ => panic!("expected modifier press"),
        }).collect();
        let released: Vec<_> = modifier_events(held, none).map(|event| match event {
            WindowEvent::KeyReleased { text } => text,
            _ => panic!("expected modifier release"),
        }).collect();
        let expected: [SharedString; 3] = [Key::Control.into(), Key::Alt.into(), Key::Shift.into()];
        assert_eq!(pressed, expected);
        assert_eq!(released, expected);
    }
}

impl App {
    fn window(&self) -> Option<Rc<LayerWindow>> { self.win.borrow().clone() }

    /// Creates the overlay surface while the window wants to be visible, destroys it when it does not.
    fn sync(&mut self, qh: &QueueHandle<Self>) {
        let wants = self.window().is_some_and(|w| w.visible.get());
        if wants && self.layer.is_none() {
            let surface = self.compositor.create_surface(qh);
            // The monitor under the pointer where the compositor can tell us (read-only IPC); otherwise the compositor
            // chooses (usually the focused one). A name that is not a live wl_output also falls back to that.
            let wanted = crate::monitors::pointer_output_name();
            let output = wanted.and_then(|name| self.output.outputs().find(|o| self.output.info(o).and_then(|i| i.name).as_deref() == Some(name.as_str())));
            let layer = self.layer_shell.create_layer_surface(qh, surface, Layer::Overlay, Some("shadowless-overlay"), output.as_ref());
            layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            layer.set_size(0, 0);
            layer.commit();
            self.layer = Some(layer);
            self.configured = false;
        } else if !wants && self.layer.is_some() {
            self.modifiers = Modifiers::default();
            if let Some(win) = self.window() { win.window.dispatch_event(WindowEvent::WindowActiveChanged(false)); }
            self.gl.window.borrow_mut().take();
            let _ = self.gl.context.make_current(&self.gl.pbuffer);
            self.layer = None; // dropping destroys the surface: exclusive keyboard focus returns to the previous client
            self.configured = false;
            if let Some(hook) = self.hooks.hidden.borrow().as_ref() { hook(); }
        }
    }

    fn create_gl(&mut self, w: u32, h: u32) -> Result<(), String> {
        let layer = self.layer.as_ref().ok_or("no surface")?;
        let surface_ptr = layer.wl_surface().id().as_ptr() as *mut std::ffi::c_void;
        let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::new(surface_ptr).ok_or("surface")?));
        let attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(raw, NonZeroU32::new(w).ok_or("w")?, NonZeroU32::new(h).ok_or("h")?);
        let surface = unsafe { self.gl.display.create_window_surface(&self.gl.config, &attrs) }.map_err(|e| format!("EGL surface: {e}"))?;
        self.gl.context.make_current(&surface).map_err(|e| format!("make_current: {e}"))?;
        let _ = surface.set_swap_interval(&self.gl.context, SwapInterval::Wait(NonZeroU32::new(1).unwrap()));
        *self.gl.window.borrow_mut() = Some(surface);
        Ok(())
    }

    fn push_size(&self) {
        if let Some(win) = self.window() {
            let physical = PhysicalSize::new(self.logical.0 * self.scale as u32, self.logical.1 * self.scale as u32);
            win.size.set(physical);
            win.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: self.scale as f32 });
            win.window.dispatch_event(WindowEvent::Resized { size: LogicalSize::new(self.logical.0 as f32, self.logical.1 as f32) });
            win.redraw.set(true);
        }
    }

    fn render(&mut self) {
        let Some(win) = self.window() else { return };
        if !self.configured || !win.visible.get() || !win.redraw.replace(false) { return }
        if self.gl.window.borrow().is_none() {
            let (w, h) = (win.size.get().width.max(1), win.size.get().height.max(1));
            if let Err(error) = self.create_gl(w, h) { eprintln!("layer host: {error}"); self.exit = true; return }
        }
        if let Err(error) = win.renderer.render() { eprintln!("layer host: render failed: {error}"); }
        if win.window.has_active_animations() { win.redraw.set(true); }
    }

    fn key(&mut self, e: &KeyEvent, repeat: bool) {
        // update_modifiers delivers the effective state, including keys held before entering.
        if is_modifier(e.keysym) { return; }
        let rebinding = self.hooks.rebinding.borrow().as_ref().is_some_and(|hook| hook());
        if repeat && rebinding { return; }
        let captured_letter = (rebinding && self.modifiers.ctrl)
            .then(|| e.keysym.key_char().filter(char::is_ascii_alphanumeric))
            .flatten().map(SharedString::from);
        let Some(text) = captured_letter.or_else(|| slint_key(e)).or_else(|| {
            // Non-text keys with no Slint equivalent still need to reach shortcut validation.
            rebinding.then(|| "\u{f8ff}".into())
        }) else { return };
        let Some(win) = self.window() else { return };
        if e.keysym == Keysym::Escape {
            // A held Escape must never walk through several navigation levels (dialog -> dashboard -> hidden).
            if repeat { return; }
            match self.hooks.escape.borrow().as_ref().map_or(EscapeAction::Hide, |hook| hook()) {
                EscapeAction::Hide => { let _ = win.window.hide(); return }
                EscapeAction::Handled => return,
                EscapeAction::Forward => {}
            }
        }
        win.window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        win.window.dispatch_event(WindowEvent::KeyReleased { text });
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, scale: i32) {
        let scale = scale.clamp(1, 4);
        if scale != self.scale { self.scale = scale; if self.configured { self.push_size(); if let Some(l) = &self.layer { let _ = l.wl_surface().set_buffer_scale(scale); } } }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wayland_client::protocol::wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}
impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        // The compositor took the surface away: hide the window so the UI state follows.
        self.gl.window.borrow_mut().take();
        let _ = self.gl.context.make_current(&self.gl.pbuffer);
        self.layer = None; self.configured = false;
        if let Some(win) = self.window() { let _ = win.window.hide(); }
        if let Some(hook) = self.hooks.hidden.borrow().as_ref() { hook(); }
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        if c.new_size.0 > 0 && c.new_size.1 > 0 { self.logical = c.new_size; }
        if self.logical.0 == 0 { self.logical = (1280, 720); }
        let _ = layer.wl_surface().set_buffer_scale(self.scale);
        self.configured = true;
        self.push_size();
    }
}
impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Keyboard && self.keyboard.is_none() { self.keyboard = self.seat.get_keyboard(qh, &seat, None).ok(); }
        if c == Capability::Pointer && self.pointer.is_none() {
            let cursor_surface = self.compositor.create_surface(qh);
            self.pointer = self.seat.get_pointer_with_theme(qh, &seat, self.shm.wl_shm(), cursor_surface, ThemeSpec::System).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Keyboard { if let Some(k) = self.keyboard.take() { k.release(); } }
        if c == Capability::Pointer { if let Some(p) = self.pointer.take() { p.pointer().release(); } }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}
impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        if let Some(win) = self.window() { win.window.dispatch_event(WindowEvent::WindowActiveChanged(true)); }
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.modifiers = Modifiers::default();
        if let Some(win) = self.window() { win.window.dispatch_event(WindowEvent::WindowActiveChanged(false)); }
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) { self.key(&e, false); }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) { self.key(&e, true); }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, next: Modifiers, _: RawModifiers, _: u32) {
        let previous = std::mem::replace(&mut self.modifiers, next);
        if let Some(win) = self.window() {
            for event in modifier_events(previous, next) { win.window.dispatch_event(event); }
        }
    }
}
impl PointerHandler for App {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        let Some(win) = self.window() else { return };
        for e in events {
            if self.layer.as_ref().is_none_or(|l| l.wl_surface() != &e.surface) { continue }
            if let PointerEventKind::Enter { .. } = e.kind {
                // Visible, themed arrow while the dashboard owns the pointer. Only this overlay surface is affected:
                // the previous client sets its own cursor again when the pointer re-enters it.
                if let Some(pointer) = &self.pointer { let _ = pointer.set_cursor(conn, CursorIcon::Default); }
            }
            let position = LogicalPosition::new(e.position.0 as f32, e.position.1 as f32);
            let button = |b: u32| match b { 0x110 => PointerEventButton::Left, 0x111 => PointerEventButton::Right, 0x112 => PointerEventButton::Middle, _ => PointerEventButton::Other };
            let ev = match e.kind {
                PointerEventKind::Motion { .. } | PointerEventKind::Enter { .. } => WindowEvent::PointerMoved { position },
                PointerEventKind::Press { button: b, .. } => WindowEvent::PointerPressed { position, button: button(b) },
                PointerEventKind::Release { button: b, .. } => WindowEvent::PointerReleased { position, button: button(b) },
                PointerEventKind::Leave { .. } => WindowEvent::PointerExited,
                PointerEventKind::Axis { horizontal, vertical, .. } => WindowEvent::PointerScrolled { position, delta_x: -horizontal.absolute as f32, delta_y: -vertical.absolute as f32 },
            };
            win.window.dispatch_event(ev);
        }
    }
}
impl ProvidesRegistryState for App { fn registry(&mut self) -> &mut RegistryState { &mut self.registry } registry_handlers![OutputState, SeatState]; }
delegate_compositor!(App);
delegate_output!(App);
delegate_seat!(App);
delegate_keyboard!(App);
delegate_pointer!(App);
delegate_layer!(App);
delegate_shm!(App);
delegate_registry!(App);
impl ShmHandler for App { fn shm_state(&mut self) -> &mut Shm { &mut self.shm } }

struct Host {
    state: RefCell<Option<(App, EventQueue<App>)>>,
    win: Rc<RefCell<Option<Rc<LayerWindow>>>>,
    gl: Rc<GlSlot>,
    wake: Arc<Wake>,
}
impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let renderer = FemtoVGRenderer::new(Gl(self.gl.clone()))?;
        let adapter = Rc::new_cyclic(|weak: &std::rc::Weak<LayerWindow>| LayerWindow {
            window: slint::Window::new(weak.clone()), renderer, size: Cell::new(PhysicalSize::new(1280, 720)),
            visible: Cell::new(false), redraw: Cell::new(true),
        });
        *self.win.borrow_mut() = Some(adapter.clone());
        Ok(adapter)
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(LoopProxy(self.wake.clone()))) }
    fn run_event_loop(&self) -> Result<(), slint::PlatformError> {
        let (mut app, mut queue) = self.state.borrow_mut().take().ok_or_else(|| slint::PlatformError::from("event loop already ran"))?;
        let qh = queue.handle();
        while !app.exit && !self.wake.quit.load(Ordering::SeqCst) {
            let jobs: Vec<Job> = self.wake.queue.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect();
            for job in jobs { job(); }
            slint::platform::update_timers_and_animations();
            app.sync(&qh);
            if app.layer.is_none() {
                let unmapped = app.hooks.unmapped.borrow_mut().take();
                if let Some(unmapped) = unmapped {
                    // Wait for the compositor to process destruction before letting Core launch the picker.
                    queue.roundtrip(&mut app).map_err(|e| slint::PlatformError::from(e.to_string()))?;
                    unmapped();
                }
            }
            // The last window was hidden: nothing left to present, leave the loop (like closing a desktop window).
            if app.window().is_some_and(|w| !w.visible.get()) && app.layer.is_none() && self.wake.quit.load(Ordering::SeqCst) { break }
            app.render();
            queue.dispatch_pending(&mut app).map_err(|e| slint::PlatformError::from(e.to_string()))?;
            queue.flush().map_err(|e| slint::PlatformError::from(e.to_string()))?;
            let guard = queue.prepare_read();
            let mut fds = [
                libc::pollfd { fd: app.conn.backend().poll_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 },
                libc::pollfd { fd: self.wake.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            ];
            // Only a visible, configured surface can redraw; while hidden the loop sleeps until Wayland, a job or a timer wakes it.
            let animating = app.configured && app.window().is_some_and(|w| w.visible.get() && w.redraw.get());
            let mut timeout: i32 = if animating { 1 } else { -1 };
            if let Some(d) = slint::platform::duration_until_next_timer_update() {
                let ms = (d.as_millis().min(i32::MAX as u128) as i32).max(1);
                timeout = if timeout < 0 { ms } else { timeout.min(ms) };
            }
            unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
            if fds[1].revents != 0 { let mut b = [0u8; 8]; unsafe { libc::read(self.wake.fd.as_raw_fd(), b.as_mut_ptr().cast(), 8) }; }
            if let Some(g) = guard { if fds[0].revents & libc::POLLIN != 0 { g.read().ok(); } else { drop(g); } }
            queue.dispatch_pending(&mut app).map_err(|e| slint::PlatformError::from(e.to_string()))?;
        }
        Ok(())
    }
}

/// Connects to the compositor and installs the layer-shell platform. Must run before the first Slint window is created.
/// Returns the hooks the UI fills in.
pub fn install() -> Result<Rc<Hooks>, String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland compositor: {e}"))?;
    let (globals, queue) = registry_queue_init::<App>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|_| "the compositor lacks zwlr_layer_shell_v1".to_owned())?;
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm: {e}"))?;
    let eventfd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
    if eventfd < 0 { return Err("eventfd".into()); }
    let wake = Arc::new(Wake { fd: unsafe { OwnedFd::from_raw_fd(eventfd) }, queue: Mutex::default(), quit: AtomicBool::new(false) });
    let gl = Rc::new(gl_init(conn.backend().display_ptr() as *mut std::ffi::c_void)?);
    let (win, hooks) = (Rc::new(RefCell::new(None)), Rc::new(Hooks::default()));
    let mut app = App {
        registry: RegistryState::new(&globals), seat: SeatState::new(&globals, &qh), output: OutputState::new(&globals, &qh),
        compositor, layer_shell, shm, conn: conn.clone(), gl: gl.clone(), win: win.clone(), layer: None,
        configured: false, scale: 1, logical: (0, 0), keyboard: None, pointer: None, hooks: hooks.clone(), exit: false,
        modifiers: Modifiers::default(),
    };
    let mut queue = queue;
    queue.roundtrip(&mut app).map_err(|e| e.to_string())?;
    slint::platform::set_platform(Box::new(Host { state: RefCell::new(Some((app, queue))), win, gl, wake })).map_err(|e| e.to_string())?;
    Ok(hooks)
}
