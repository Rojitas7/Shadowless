//! Offscreen contact sheet of the real Slint `IndicatorView` (software renderer, fake clock).
//! Usage: indicator-shots <out.ppm>. Rows = states, columns = time offsets; three backgrounds side by side.
//! Also runs the "temporary feedback returns to the *current* capture state" check and exits non-zero if it fails.
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

slint::include_modules!();

static CLOCK_MS: AtomicU64 = AtomicU64::new(0);
thread_local! { static WIN: RefCell<Option<Rc<MinimalSoftwareWindow>>> = RefCell::new(None); }
struct P;
impl Platform for P {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WIN.with(|c| *c.borrow_mut() = Some(w.clone()));
        Ok(w)
    }
    fn duration_since_start(&self) -> Duration { Duration::from_millis(CLOCK_MS.load(Ordering::Relaxed)) }
}

const S: usize = 4; // 30 px logical -> 120 px
const N: usize = 30 * S;

fn advance(ms: u64) {
    // Slint only keeps `animation-tick()` alive if a frame is rendered after every tick: render each slice.
    // step in 16 ms slices so Timers/animations see intermediate ticks
    let mut left = ms;
    while left > 0 { let d = left.min(16); CLOCK_MS.fetch_add(d, Ordering::Relaxed); std::thread::sleep(Duration::from_millis(d)); slint::platform::update_timers_and_animations(); WIN.with(|c| { if let Some(w) = c.borrow().as_ref() { let mut p = vec![PremultipliedRgbaColor { red: 0, green: 0, blue: 0, alpha: 0 }; N * N]; w.request_redraw(); w.draw_if_needed(|r| { r.render(&mut p, N); }); } }); left -= d; }
}

fn frame(win: &Rc<MinimalSoftwareWindow>) -> Vec<PremultipliedRgbaColor> {
    let mut pix = vec![PremultipliedRgbaColor { red: 0, green: 0, blue: 0, alpha: 0 }; N * N];
    win.request_redraw();
    win.draw_if_needed(|r| { r.render(&mut pix, N); });
    pix
}

fn bg(kind: usize, x: usize, y: usize) -> [u8; 3] {
    match kind {
        0 => [0xe9, 0xec, 0xf1],
        1 => [0x0c, 0x0e, 0x10],
        _ => { // synthetic "gameplay": sky-to-ground gradient with bright and noisy patches (no third-party art)
            let t = y as f32 / N as f32;
            let n = ((x * 7 + y * 13) % 29) as f32 / 29.0;
            let r = 40.0 + 150.0 * (1.0 - t) + 40.0 * n; let g = 90.0 + 90.0 * (1.0 - t) + 50.0 * n; let b = 60.0 + 150.0 * (1.0 - t) * 0.6 + 30.0 * n;
            if (x / 20 + y / 20) % 3 == 0 { [(r * 1.3).min(255.0) as u8, (g * 1.3).min(255.0) as u8, (b * 0.8) as u8] } else { [r as u8, g as u8, b as u8] }
        }
    }
}

fn main() {
    slint::platform::set_platform(Box::new(P)).unwrap();
    let ui = IndicatorView::new().unwrap();
    ui.show().unwrap();
    let win = WIN.with(|c| c.borrow().clone()).unwrap();
    win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S as f32 });
    win.set_size(PhysicalSize::new(N as u32, N as u32));
    advance(200); // entrance fade

    // (label, replay, recording, paused, feedback)
    let states: [(&str, bool, bool, bool, &str); 10] = [
        ("replay", true, false, false, ""), ("recording", false, true, false, ""), ("replay+rec", true, true, false, ""),
        ("replay+rec paused", true, true, true, ""), ("rec paused", false, true, true, ""), ("saving", true, false, false, "saving"),
        ("saved", true, true, false, "saved"), ("error", true, false, false, "error"), ("marker", true, true, false, "marker"), ("unknown", true, false, false, "unknown"),
    ];
    let times: Vec<u64> = std::env::var("TIMES").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or(vec![0, 450, 1100]); // spin phase offsets (cumulative ms)
    let cols = times.len() * 3;
    let (w, h) = (cols * N, states.len() * N);
    let mut out = vec![0u8; w * h * 3];
    for (row, (_, rep, rec, pau, fb)) in states.iter().enumerate() {
        ui.set_replay(*rep); ui.set_recording(*rec); ui.set_paused(*pau); ui.set_feedback((*fb).into());
        advance(std::env::var("PRE").ok().and_then(|v| v.parse().ok()).unwrap_or(300)); // settle time after a state change (PRE=0 shows entrance pops)
        for (ti, dt) in times.iter().enumerate() {
            if ti > 0 { advance(*dt - times[ti - 1]); }
            let pix = frame(&win);
            for b in 0..3 {
                for y in 0..N { for x in 0..N {
                    let p = pix[y * N + x]; let base = bg(b, x, y);
                    let a = p.alpha as u32; // premultiplied over opaque
                    let o = [p.red, p.green, p.blue];
                    for c in 0..3 { let v = o[c] as u32 + base[c] as u32 * (255 - a) / 255; out[((row * N + y) * w + (b * times.len() + ti) * N + x) * 3 + c] = v.min(255) as u8; }
                } }
            }
        }
    }
    let path = std::env::args().nth(1).expect("out.ppm");
    let mut f = format!("P6\n{w} {h}\n255\n").into_bytes(); f.extend_from_slice(&out);
    std::fs::write(&path, f).unwrap();

    // Effective-state check: feedback "saved" shown while the capture state changes underneath; clearing it must show the *current* state.
    ui.set_replay(true); ui.set_recording(false); ui.set_paused(false); ui.set_feedback("saved".into()); advance(300);
    ui.set_recording(true); ui.set_replay(false); advance(400); // state changed during the animation
    ui.set_feedback("".into()); advance(300);
    let after = frame(&win);
    ui.set_feedback("".into()); // reference: recording-only rendered directly
    advance(16); let reference = frame(&win);
    let same = after.iter().zip(reference.iter()).all(|(a, b)| a.red == b.red && a.green == b.green && a.blue == b.blue && a.alpha == b.alpha);
    println!("revert-to-current-state: {}", if same { "OK" } else { "MISMATCH" });
    if !same { std::process::exit(1); }
}
