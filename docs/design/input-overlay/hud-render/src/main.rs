//! Renders the real InputHudView with a layout JSON to a straight-alpha RGBA file (concept previews only).
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, ModelRc, PhysicalSize, VecModel};
use std::{cell::RefCell, rc::Rc, time::Duration};
slint::include_modules!();
thread_local! { static WIN: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) }; }
struct P;
impl Platform for P {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WIN.with(|c| *c.borrow_mut() = Some(w.clone()));
        Ok(w)
    }
    fn duration_since_start(&self) -> Duration { Duration::ZERO }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (layout, pressed, out) = (&a[1], a[2].split(',').map(String::from).collect::<Vec<_>>(), &a[3]);
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(layout).unwrap()).unwrap();
    slint::platform::set_platform(Box::new(P)).unwrap();
    let ui = InputHudView::new().unwrap();
    let unit = 28.0f32;
    let keys: Vec<HudKey> = j["elements"].as_array().unwrap().iter().map(|e| {
        let id = e["id"].as_str().unwrap_or("");
        HudKey {
            label: e["label"].as_str().unwrap_or("").into(), shape: e["shape"].as_str().unwrap().into(),
            x: e["x"].as_f64().unwrap() as f32, y: e["y"].as_f64().unwrap() as f32,
            w: e["w"].as_f64().unwrap() as f32, h: e["h"].as_f64().unwrap() as f32,
            decoration: id.is_empty(), down: pressed.iter().any(|p| p == id),
        }
    }).collect();
    ui.set_keys(ModelRc::new(VecModel::from(keys)));
    let (w, h) = ((j["width"].as_f64().unwrap() as f32 * unit) as usize + 2, (j["height"].as_f64().unwrap() as f32 * unit) as usize + 2);
    ui.show().unwrap();
    let win = WIN.with(|c| c.borrow_mut().take()).unwrap();
    win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
    let (pw, ph) = (w * 2, h * 2);
    win.set_size(PhysicalSize::new(pw as u32, ph as u32));
    slint::platform::update_timers_and_animations();
    let mut px = vec![PremultipliedRgbaColor::default(); pw * ph];
    win.draw_if_needed(|r| { r.render(&mut px, pw); });
    let mut raw = Vec::with_capacity(pw * ph * 4);
    for p in px {
        let un = |c: u8| if p.alpha == 0 { 0 } else { ((c as u32 * 255) / p.alpha as u32).min(255) as u8 };
        raw.extend([un(p.red), un(p.green), un(p.blue), p.alpha]);
    }
    std::fs::write(out, raw).unwrap();
    println!("{pw}x{ph}");
}
