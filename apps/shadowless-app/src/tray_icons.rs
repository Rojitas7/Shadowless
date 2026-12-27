//! Lightweight pre-rendered RGBA/ARGB System Tray frames matching `overlay-common`'s
//! circular replay-ring indicator (Idle grey, Replay accent, Saving 8-frame spin, Recording red, Error X).

use std::f32::consts::TAU;

pub const SAVING_FRAMES: u8 = 8;
pub const REPLAY_FRAMES: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayVisual {
    Idle,
    Replay { accent: [u8; 3], frame: u8 },
    Saving { accent: [u8; 3], frame: u8 },
    Recording { accent: [u8; 3], replay: bool, paused: bool, frame: u8 },
    Error,
}

impl TrayVisual {
    pub fn is_animated(self) -> bool {
        matches!(
            self,
            Self::Saving { .. }
                | Self::Replay { .. }
                | Self::Recording { replay: true, .. }
        )
    }

    pub fn frame_count(self) -> u8 {
        match self {
            Self::Saving { .. } => SAVING_FRAMES,
            Self::Replay { .. } | Self::Recording { replay: true, .. } => REPLAY_FRAMES,
            _ => 1,
        }
    }

    pub fn step_ms(self) -> u64 {
        match self {
            Self::Saving { .. } => 125,
            Self::Replay { .. } | Self::Recording { replay: true, .. } => 183,
            _ => 0,
        }
    }

    pub fn with_frame(self, frame: u8) -> Self {
        match self {
            Self::Saving { accent, .. } => Self::Saving { accent, frame: frame % SAVING_FRAMES },
            Self::Replay { accent, .. } => Self::Replay { accent, frame: frame % REPLAY_FRAMES },
            Self::Recording { accent, replay: true, paused, .. } => {
                Self::Recording { accent, replay: true, paused, frame: frame % REPLAY_FRAMES }
            }
            other => other,
        }
    }
}

pub fn accent_rgb_from_name(name: &str) -> [u8; 3] {
    match name {
        "mint" => [0x63, 0xe0, 0xbd],
        "blue" => [0x64, 0xb5, 0xf6],
        "rose" => [0xff, 0x66, 0x66],
        "amber" => [0xf5, 0xb9, 0x4c],
        _ => [0xb6, 0x9a, 0xf7], // violet
    }
}

/// Renders an RGBA buffer (`size * size * 4`, premultiplied-free straight RGBA) using 2x2 supersampling.
pub fn render_rgba(size: u32, visual: TrayVisual) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let half = s * 0.5;
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in [0.25f32, 0.75] {
                for sx in [0.25f32, 0.75] {
                    let px = (x as f32 + sx - half) / half; // -1..1
                    let py = (y as f32 + sy - half) / half;
                    let c = sample(px, py, visual);
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let a = (acc[3] * 0.25).clamp(0.0, 1.0);
            let idx = ((y * size + x) * 4) as usize;
            if a > 0.001 {
                let inv = 1.0 / (a * 4.0);
                out[idx] = ((acc[0] * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 1] = ((acc[1] * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 2] = ((acc[2] * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Network-byte-order ARGB32 pixmap for Linux StatusNotifierItem (`IconPixmap`).
pub fn render_argb32(size: u32, visual: TrayVisual) -> Vec<u8> {
    let rgba = render_rgba(size, visual);
    let mut argb = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        argb.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
    }
    argb
}

/// Encodes a 32x32 PNG for Windows `CreateIconFromResourceEx`.
#[cfg(windows)]
pub fn render_png_32(visual: TrayVisual) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let rgba = render_rgba(32, visual);
    let mut buf = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut buf);
    encoder.write_image(&rgba, 32, 32, image::ExtendedColorType::Rgba8).ok()?;
    Some(buf)
}

fn to_f(rgb: [u8; 3]) -> [f32; 3] {
    [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0]
}

fn blend(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let a = src[3] + dst[3] * (1.0 - src[3]);
    if a <= 0.0001 {
        return [0.0; 4];
    }
    [
        (src[0] * src[3] + dst[0] * dst[3] * (1.0 - src[3])) / a,
        (src[1] * src[3] + dst[1] * dst[3] * (1.0 - src[3])) / a,
        (src[2] * src[3] + dst[2] * dst[3] * (1.0 - src[3])) / a,
        a,
    ]
}

fn sample(x: f32, y: f32, visual: TrayVisual) -> [f32; 4] {
    let r = (x * x + y * y).sqrt();
    if r > 0.96 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    // Dark circular disc (#11171a) + rim (#344047)
    let mut col = if r > 0.86 {
        let rim = to_f([0x34, 0x40, 0x47]);
        [rim[0], rim[1], rim[2], 1.0]
    } else {
        let bg = to_f([0x11, 0x17, 0x1a]);
        [bg[0], bg[1], bg[2], 1.0]
    };

    if matches!(visual, TrayVisual::Error) {
        // Red X matching overlay-common error state (#ff5f63)
        let d1 = (x - y).abs() * std::f32::consts::FRAC_1_SQRT_2;
        let d2 = (x + y).abs() * std::f32::consts::FRAC_1_SQRT_2;
        if x.abs() <= 0.44 && y.abs() <= 0.44 && (d1 <= 0.11 || d2 <= 0.11) {
            let err = to_f([0xff, 0x5f, 0x63]);
            col = blend(col, [err[0], err[1], err[2], 1.0]);
        }
        return col;
    }

    // Subtle track ring
    let r_ring = 0.60;
    if (r - r_ring).abs() <= 0.095 {
        let tr = to_f([0x50, 0x60, 0x67]);
        col = blend(col, [tr[0], tr[1], tr[2], 0.30]);
    }

    let idle_grey = [0x8a, 0x96, 0x9e];
    let amber = [0xf2, 0xc2, 0x42];
    let red = [0xef, 0x44, 0x44];

    // Ring dashes
    let (show_ring, ring_rgb, short_dashes, spin_rad) = match visual {
        TrayVisual::Idle => (true, idle_grey, false, 0.0),
        TrayVisual::Replay { accent, frame } => {
            (true, accent, false, ((frame % REPLAY_FRAMES) as f32 / REPLAY_FRAMES as f32) * TAU)
        }
        TrayVisual::Saving { frame, .. } => {
            (true, amber, true, ((frame % SAVING_FRAMES) as f32 / SAVING_FRAMES as f32) * TAU)
        }
        TrayVisual::Recording { accent, replay, frame, .. } => (
            replay,
            accent,
            false,
            if replay { ((frame % REPLAY_FRAMES) as f32 / REPLAY_FRAMES as f32) * TAU } else { 0.0 },
        ),
        TrayVisual::Error => (false, idle_grey, false, 0.0),
    };

    if show_ring && (r - r_ring).abs() <= 0.115 {
        let mut ang = y.atan2(x) - spin_rad;
        ang = ang.rem_euclid(TAU);
        let deg = ang.to_degrees();
        let on_dash = if short_dashes {
            (deg % 60.0) <= 34.0
        } else {
            (deg % 120.0) <= 84.0
        };
        if on_dash {
            let c = to_f(ring_rgb);
            col = blend(col, [c[0], c[1], c[2], 1.0]);
        }
    }

    // Center glyph: pause bars, red recording dot, or accent/grey dot
    match visual {
        TrayVisual::Recording { paused: true, .. } => {
            if y.abs() <= 0.26 && ((x + 0.14).abs() <= 0.075 || (x - 0.14).abs() <= 0.075) {
                let c = to_f(amber);
                col = blend(col, [c[0], c[1], c[2], 1.0]);
            }
        }
        TrayVisual::Recording { paused: false, .. } => {
            if r <= 0.25 {
                let c = to_f(red);
                col = blend(col, [c[0], c[1], c[2], 1.0]);
            }
        }
        TrayVisual::Idle => {
            if r <= 0.20 {
                let c = to_f(idle_grey);
                col = blend(col, [c[0], c[1], c[2], 1.0]);
            }
        }
        TrayVisual::Replay { accent, .. } => {
            if r <= 0.20 {
                let c = to_f(accent);
                col = blend(col, [c[0], c[1], c[2], 1.0]);
            }
        }
        TrayVisual::Saving { .. } => {
            if r <= 0.20 {
                let c = to_f(amber);
                col = blend(col, [c[0], c[1], c[2], 1.0]);
            }
        }
        TrayVisual::Error => {}
    }

    col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_distinct_tray_frames_for_idle_replay_saving_recording_and_error() {
        let accent = [0x63, 0xe0, 0xbd];
        let idle = render_argb32(24, TrayVisual::Idle);
        let replay0 = render_argb32(24, TrayVisual::Replay { accent, frame: 0 });
        let replay3 = render_argb32(24, TrayVisual::Replay { accent, frame: 3 });
        let saving0 = render_argb32(24, TrayVisual::Saving { accent, frame: 0 });
        let saving3 = render_argb32(24, TrayVisual::Saving { accent, frame: 3 });
        let rec_only = TrayVisual::Recording { accent: [0xb6, 0x9a, 0xf7], replay: false, paused: false, frame: 0 };
        let rec_replay0 = TrayVisual::Recording { accent: [0xb6, 0x9a, 0xf7], replay: true, paused: false, frame: 0 };
        let rec_replay3 = rec_replay0.with_frame(3);
        let rec = render_argb32(24, rec_only);
        let err = render_argb32(24, TrayVisual::Error);

        assert_eq!(idle.len(), 24 * 24 * 4);
        assert_ne!(idle, replay0);
        assert_ne!(replay0, replay3);
        assert_ne!(saving0, saving3);
        assert_ne!(render_argb32(24, rec_replay0), render_argb32(24, rec_replay3));
        assert_ne!(rec, replay0);
        assert_ne!(err, idle);

        assert!(!TrayVisual::Idle.is_animated());
        assert!(!TrayVisual::Error.is_animated());
        assert!(!rec_only.is_animated());
        assert!(TrayVisual::Replay { accent, frame: 0 }.is_animated());
        assert!(rec_replay0.is_animated());
        assert!(TrayVisual::Saving { accent, frame: 0 }.is_animated());
    }
}
