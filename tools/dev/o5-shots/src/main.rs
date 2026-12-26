//! LEGACY_PARITY O5 check: Slint's software renderer ignores `transform-scale` / `transform-rotation` (#6068). The
//! affected elements now get their size and shape from geometry; this renders the real components offscreen (software
//! renderer, fake clock) over several frames and checks that geometry. Exit code 0 = every check passed.
//! Usage: `cargo run --release` (optional `OUT=dir` writes PPM frames for a visual look).
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, ModelRc, PhysicalSize, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

slint::include_modules!();

static CLOCK_MS: AtomicU64 = AtomicU64::new(0);
thread_local! { static WIN: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) }; }
struct P;
impl Platform for P {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WIN.with(|c| *c.borrow_mut() = Some(w.clone()));
        Ok(w)
    }
    fn duration_since_start(&self) -> Duration {
        Duration::from_millis(CLOCK_MS.load(Ordering::Relaxed))
    }
}

struct Frame {
    w: usize,
    h: usize,
    px: Vec<PremultipliedRgbaColor>,
}

impl Frame {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let p = self.px[y * self.w + x];
        [p.red, p.green, p.blue]
    }
    /// Bounding box (x0, y0, x1, y1 inclusive) of pixels close to `rgb`, inside `region`.
    fn bbox(&self, rgb: [u8; 3], tol: i32, region: (usize, usize, usize, usize)) -> Option<(usize, usize, usize, usize)> {
        let mut b: Option<(usize, usize, usize, usize)> = None;
        for y in region.1..region.3.min(self.h) {
            for x in region.0..region.2.min(self.w) {
                let p = self.at(x, y);
                if (0..3).all(|i| (p[i] as i32 - rgb[i] as i32).abs() <= tol) {
                    b = Some(b.map_or((x, y, x, y), |(a, c, d, e)| (a.min(x), c.min(y), d.max(x), e.max(y))));
                }
            }
        }
        b
    }
    fn save(&self, name: &str) {
        let Some(dir) = std::env::var_os("OUT") else { return };
        let mut out = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        for p in &self.px {
            out.extend([p.red, p.green, p.blue]);
        }
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).unwrap();
    }
}

struct Host {
    win: Rc<MinimalSoftwareWindow>,
    w: usize,
    h: usize,
}

impl Host {
    fn take(w: usize, h: usize, scale: f32) -> Self {
        let win = WIN.with(|c| c.borrow_mut().take()).unwrap();
        win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
        win.set_size(PhysicalSize::new(w as u32, h as u32));
        Self { win, w, h }
    }
    fn frame(&self) -> Frame {
        let mut px = vec![PremultipliedRgbaColor { red: 0, green: 0, blue: 0, alpha: 0 }; self.w * self.h];
        self.win.request_redraw();
        self.win.draw_if_needed(|r| {
            r.render(&mut px, self.w);
        });
        Frame { w: self.w, h: self.h, px }
    }
    /// Advance the fake clock in 16 ms slices, rendering each one (Slint keeps animations alive only while drawing).
    fn advance(&self, ms: u64) {
        let mut left = ms;
        while left > 0 {
            let d = left.min(16);
            CLOCK_MS.fetch_add(d, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let _ = self.frame();
            left -= d;
        }
    }
}

fn rgb(hex: u32) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

struct Report(Vec<String>);
impl Report {
    fn check(&mut self, ok: bool, what: String) {
        println!("{} {what}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            self.0.push(what);
        }
    }
}

/// (a) Saved-clip toast: the large style's 1.35x glyph, on every frame of the entrance.
fn toast(report: &mut Report) {
    let width = |large: bool| -> Vec<usize> {
        let ui = ToastView::new().unwrap();
        ui.show().unwrap();
        let host = Host::take(960, 400, 2.0);
        ui.set_large(large);
        ui.set_toasts(ModelRc::new(VecModel::from(vec![ToastData { id: 1, kind: "saved".into(), title: "Clip saved".into(), detail: "".into(), out: false }])));
        let mut widths = Vec::new();
        for (i, step) in [16u64, 60, 120, 240, 400].into_iter().enumerate() {
            host.advance(step);
            let f = host.frame();
            f.save(&format!("toast-{}-{i}", if large { "large" } else { "small" }));
            // The check mark is the only toast-tone shape left of the title; the life bar (also in the tone) is a
            // wide row at the bottom of the card, excluded by keeping rows where the tone spans < 25 % of the width.
            let tone = rgb(0xb69af7);
            let rows: Vec<usize> = (0..f.h).filter(|&y| {
                let n = (0..f.w).filter(|&x| (0..3).all(|i| (f.at(x, y)[i] as i32 - tone[i] as i32).abs() <= 24)).count();
                n > 0 && n < f.w / 4
            }).collect();
            let b = rows.first().and_then(|&y0| f.bbox(tone, 24, (0, y0, f.w, rows.last().unwrap() + 1)));
            widths.push(b.map_or(0, |b| b.2 - b.0 + 1));
        }
        ui.hide().unwrap();
        widths
    };
    let small = width(false);
    let large = width(true);
    println!("     toast glyph+box widths small {small:?} large {large:?}");
    let (s, l) = (*small.last().unwrap() as f32, *large.last().unwrap() as f32);
    report.check(s > 0.0 && l / s > 1.25, format!("toast: large saved glyph is larger than the small one ({l} vs {s} px)"));
    // Frames 0-1 are inside the 170 ms entrance fade; from 140 ms on the glyph has its final size on every frame.
    let steady = |v: &[usize]| v[2..].iter().all(|w| w.abs_diff(*v.last().unwrap()) <= 1); // 1 px of fade antialiasing
    report.check(steady(&large) && steady(&small),
        "toast: glyph keeps its size on every frame after the fade-in".into());
}

/// (b) Quick menu tile: icon grows 1.05x over 200 ms when focused, without moving the layout.
fn tile_hover(report: &mut Report) {
    let ui = MenuView::new().unwrap();
    ui.show().unwrap();
    let host = Host::take(1600, 900, 1.0);
    ui.set_replay(false);
    ui.set_fi(1);
    host.advance(400);
    ui.set_fi(0);
    let mut widths = Vec::new();
    for (i, step) in [0u64, 50, 50, 100, 200].into_iter().enumerate() {
        host.advance(step);
        let f = host.frame();
        f.save(&format!("tile-{i}"));
        // Only the focused tile's icon is drawn in the accent colour (replay off: no live dot).
        // Icon row only (the focus underline below the subtitle is accent too).
        widths.push(f.bbox(rgb(0xb69af7), 40, (0, 300, f.w, 445)).map_or(0, |b| b.2 - b.0 + 1));
    }
    println!("     focused icon widths over 0/50/100/200/400 ms: {widths:?}");
    let (first, last) = (widths[0] as f32, *widths.last().unwrap() as f32);
    report.check(first > 0.0 && (last / first - 1.05).abs() < 0.03, format!("tile: focused icon ends 1.05x ({last} vs {first} px)"));
    let between = widths[1..widths.len() - 1].iter().any(|w| (widths[0] + 1..*widths.last().unwrap()).contains(w));
    report.check(widths.windows(2).all(|w| w[1] >= w[0]) && between, "tile: growth is animated (intermediate frame between rest and hover)".into());
    ui.hide().unwrap();
}

/// (c) Quick menu on a small screen: shrunk through the scale factor, the panel fits with a margin on every side.
fn menu_fit(report: &mut Report) {
    // Same formula as `menu_fit` in apps/overlay-layer/src/main.rs (unit-tested there).
    let fit = |w: f32, h: f32| (w * 0.94 / 1100.0).min(h * 0.9 / 600.0).min(1.0);
    for (w, h) in [(1024usize, 576usize), (1280, 600), (1920, 1080)] {
        let k = fit(w as f32, h as f32);
        let ui = MenuView::new().unwrap();
        ui.show().unwrap();
        let host = Host::take(w, h, k);
        host.advance(400);
        let f = host.frame();
        f.save(&format!("menu-{w}x{h}"));
        let panel = f.bbox(rgb(0x141719), 3, (0, 0, w, h));
        let fits = panel.is_some_and(|(x0, y0, x1, y1)| x0 > 0 && y0 > 0 && x1 < w - 1 && y1 < h - 1);
        report.check(fits, format!("menu {w}x{h} (k {k:.3}): panel {panel:?} inside the surface"));
        ui.hide().unwrap();
    }
    // Control: without the host's fit (the old transform-scale path) the 1024x576 menu is clipped.
    let ui = MenuView::new().unwrap();
    ui.show().unwrap();
    let host = Host::take(1024, 576, 1.0);
    host.advance(400);
    let panel = host.frame().bbox(rgb(0x141719), 3, (0, 0, 1024, 576));
    report.check(panel.is_some_and(|(x0, y0, x1, y1)| x0 == 0 || y0 == 0 || x1 == 1023 || y1 == 575), format!("menu control: unscaled 1024x576 clips ({panel:?})"));
    ui.hide().unwrap();
}

/// (e) Editor timeline: markers are 45-degree diamonds, 1.2x selected and 0.8x otherwise.
fn markers(report: &mut Report) {
    let ui = TimelineCheck::new().unwrap();
    ui.show().unwrap();
    let host = Host::take(800, 180, 2.0);
    ui.set_selected(0);
    host.advance(50);
    let f = host.frame();
    f.save("timeline");
    let marker = rgb(0xe8b86a);
    // Marker 0 at 2.5 s (x ~105 logical), marker 1 at 7.5 s (x ~295); diamonds sit around y 10.5 logical.
    let a = f.bbox(marker, 6, (150, 0, 270, 44));
    let b = f.bbox(marker, 6, (530, 0, 650, 44));
    println!("     diamonds: selected {a:?}, other {b:?}");
    if let (Some(a), Some(b)) = (a, b) {
        let (wa, wb) = ((a.2 - a.0 + 1) as f32, (b.2 - b.0 + 1) as f32);
        report.check((wa / wb - 1.5).abs() < 0.2, format!("timeline: selected diamond is 1.5x the other ({wa} vs {wb} px)"));
        // A diamond leaves its bounding-box corners empty; an unrotated square would fill them.
        let corner_empty = |b: (usize, usize, usize, usize)| [(b.0, b.1), (b.2, b.1), (b.0 + 1, b.1 + 1), (b.2 - 1, b.1 + 1)]
            .iter().all(|&(x, y)| f.at(x, y) != marker);
        report.check(corner_empty(a) && corner_empty(b), "timeline: markers are rotated (bounding-box corners empty)".into());
    } else {
        report.check(false, "timeline: both markers drawn".into());
    }
    ui.set_selected(1);
    host.advance(50);
    let g = host.frame();
    let a2 = g.bbox(marker, 6, (150, 0, 270, 44)).map(|b| b.2 - b.0 + 1);
    let b2 = g.bbox(marker, 6, (530, 0, 650, 44)).map(|b| b.2 - b.0 + 1);
    report.check(a2 < b2, format!("timeline: selection moves the larger diamond ({a2:?} < {b2:?})"));
}

fn main() {
    slint::platform::set_platform(Box::new(P)).unwrap();
    let mut report = Report(Vec::new());
    toast(&mut report);
    tile_hover(&mut report);
    menu_fit(&mut report);
    markers(&mut report);
    if report.0.is_empty() {
        println!("o5-shots: all checks passed");
    } else {
        println!("o5-shots: {} failed", report.0.len());
        std::process::exit(1);
    }
}
