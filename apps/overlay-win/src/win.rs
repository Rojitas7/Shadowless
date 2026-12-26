use std::error::Error;
use std::io;
use std::mem::zeroed;
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{RECT, WAIT_FAILED};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::Threading::INFINITE;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::pipe::{self, Feed};
use crate::state::{jstr, State, SAVED_WAV};
use crate::view::SoftwarePlatform;
use crate::window::{self, Monitor, Surface, DISPLAY_CHANGED};

const FRAME: Duration = Duration::from_millis(16);
const TOPMOST: Duration = Duration::from_millis(250);

pub fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let selftest = args.iter().any(|a| a == "--selftest");
    let path = args
        .first()
        .filter(|a| !a.to_string_lossy().starts_with("--"));
    if !selftest && path.is_none() {
        return Err("usage: overlay-win <overlay pipe> [--no-menu] [--exit-with-core]".into());
    }
    let platform = SoftwarePlatform::default();
    slint::platform::set_platform(Box::new(platform.clone()))?;
    window::register()?;
    if selftest {
        return self_test(&platform);
    }

    let exit_with_core = args.iter().any(|a| a == "--exit-with-core");
    eprintln!("overlay-win: starting exit_with_core={exit_with_core}");
    let (wake, feed) = pipe::spawn(path.unwrap().into(), exit_with_core)?;
    let mut state = State::default();
    let mut monitors: Vec<Monitor> = Vec::new();
    let mut deadline = None;
    let mut next_frame = Instant::now();
    let mut next_raise = Instant::now();

    while pump_messages() {
        let mut changed = false;
        for message in feed.try_iter() {
            changed = true;
            match message {
                Feed::Disconnected(result) if exit_with_core => return Ok(result?),
                Feed::Disconnected(_) => state = State::default(),
                Feed::Line(line) => {
                    let event = jstr(&line, "ev").unwrap_or_default();
                    if event == "quit" {
                        return Ok(());
                    }
                    if state.apply_event(&event, &line, Instant::now()) {
                        // SND_MEMORY | SND_ASYNC requires the WAV to outlive playback.
                        unsafe {
                            PlaySoundW(
                                SAVED_WAV.as_ptr().cast(),
                                null_mut(),
                                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                            );
                        }
                    }
                }
            }
        }

        let now = Instant::now();
        changed |= deadline.is_some_and(|time| time <= now);
        deadline = state.tick(now);
        if DISPLAY_CHANGED.with(|dirty| dirty.replace(false)) {
            monitors.clear();
            changed = true;
        }
        slint::platform::update_timers_and_animations();
        if changed {
            if !state.indicator_visible() && state.toasts.is_empty() {
                monitors.clear();
            } else {
                if monitors.is_empty() {
                    monitors = Monitor::enumerate()?;
                }
                for monitor in &mut monitors {
                    monitor.sync(&platform, &state)?;
                }
            }
        }

        let skipped = now < next_frame;
        if !skipped {
            for surface in surfaces_mut(&mut monitors) {
                surface.render()?;
            }
            next_frame = Instant::now() + FRAME;
        }
        if now >= next_raise {
            for surface in surfaces_mut(&mut monitors) {
                surface.raise();
            }
            next_raise = now + TOPMOST;
        }

        let mut wait = INFINITE;
        let now = Instant::now();
        let mut limit = |duration: Duration| {
            wait = wait.min((duration.as_millis() + 1).min(u128::from(INFINITE - 1)) as u32);
        };
        let mut visible = monitors
            .iter()
            .flat_map(|m| m.surfaces.iter().flatten())
            .peekable();
        if visible.peek().is_some() {
            limit(next_raise.saturating_duration_since(now));
            if skipped || visible.any(Surface::animate) {
                limit(next_frame.saturating_duration_since(now));
            }
        }
        if let Some(deadline) = deadline {
            limit(deadline.saturating_duration_since(now));
        }
        if let Some(duration) = slint::platform::duration_until_next_timer_update() {
            limit(duration);
        }
        let handle = wake.as_raw_handle();
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(1, &handle, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if result == WAIT_FAILED {
            return Err(io::Error::last_os_error().into());
        }
    }
    Ok(())
}

fn surfaces_mut(monitors: &mut [Monitor]) -> impl Iterator<Item = &mut Surface> {
    monitors
        .iter_mut()
        .flat_map(|monitor| monitor.surfaces.iter_mut().flatten())
}

fn pump_messages() -> bool {
    unsafe {
        let mut msg: MSG = zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                return false;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

fn self_test(platform: &SoftwarePlatform) -> Result<(), Box<dyn Error>> {
    let mut state = State::default();
    let now = Instant::now();
    state.apply_event("replay", r#"{"ev":"replay","on":true}"#, now);
    let mut monitors = Monitor::enumerate()?;
    let monitor = monitors.first_mut().ok_or("self-test requires a display")?;
    monitor.sync(platform, &state)?;
    let surface = monitor.surfaces[0]
        .as_mut()
        .ok_or("indicator was not created")?;
    let deadline = now + Duration::from_millis(500);
    while pump_messages() {
        slint::platform::update_timers_and_animations();
        surface.render()?;
        if surface.has_pixels() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(FRAME);
    }
    let (visible, style_ok, width, height) = unsafe {
        let style = GetWindowLongW(surface.hwnd, GWL_EXSTYLE) as u32;
        let mut rect: RECT = zeroed();
        if GetWindowRect(surface.hwnd, &mut rect) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        (
            IsWindowVisible(surface.hwnd) != 0,
            style & window::STYLE == window::STYLE,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
    };
    let painted = surface.shown && surface.has_pixels();
    let ok = painted
        && style_ok
        && visible
        && width == surface.size.width as i32
        && height == surface.size.height as i32;
    let status = if ok { "pass" } else { "fail" };
    println!(
        r#"{{"selftest":"{status}","update_layered_window":{painted},"ex_style_ok":{style_ok},"visible_flag":{visible},"size":[{width},{height}],"note":"window-API readback only; not a visibility test"}}"#,
    );
    if ok {
        Ok(())
    } else {
        Err("window self-test failed".into())
    }
}
