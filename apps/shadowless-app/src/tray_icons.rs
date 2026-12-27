//! Crisp analytical-SDF RGBA/ARGB System Tray frames matching the official Shadowless
//! 2-arc circular logo (`overlay.slint` IndicatorView + `icons.slint` Ring + `shadowless-256.png`:
//! dark disc, slate rim, grey track, 2 round-capped arcs of 163.2° and 105.9°, and solid center dot)
//! across Idle, Replay (spinning), Saving, Recording, and Error states.

use std::f32::consts::{PI, TAU};

pub const SAVING_FRAMES: u8 = 8;
pub const REPLAY_FRAMES: u8 = 16;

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
            Self::Saving { .. } => 110,
            Self::Replay { .. } | Self::Recording { replay: true, .. } => 125,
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

/// Renders a straight-RGBA buffer (`size * size * 4`) using analytical SDF antialiasing so
/// 24x24, 32x32, and 48x48 tray icons stay razor-sharp with true round-capped arcs.
pub fn render_rgba(size: u32, visual: TrayVisual) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let half = s * 0.5;
    // Pixel width in normalized [-1, 1] coordinates (gives smooth ~1px anti-aliased edges).
    let aa = (2.0 / s).max(0.015);
    for y in 0..size {
        for x in 0..size {
            let px = (x as f32 + 0.5 - half) / half;
            let py = (y as f32 + 0.5 - half) / half;
            let c = sample_sdf(px, py, aa, visual);
            let idx = ((y * size + x) * 4) as usize;
            if c[3] > 0.001 {
                out[idx] = (c[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 1] = (c[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 2] = (c[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 3] = (c[3].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Renders a supersampled straight-RGBA buffer (`size * size * 4`) using `ss x ss`
/// grid samples per pixel for crisp master PNG/ICO logo assets.
#[allow(dead_code)]
pub fn render_rgba_supersampled(size: u32, ss: u32, visual: TrayVisual) -> Vec<u8> {
    let ss = ss.max(1);
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let half = s * 0.5;
    let aa = (1.6 / (s * ss as f32)).max(0.008);
    let inv = 1.0 / (ss * ss) as f32;
    for y in 0..size {
        for x in 0..size {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut acc_a = 0.0f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss as f32 - half) / half;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss as f32 - half) / half;
                    let c = sample_sdf(px, py, aa, visual);
                    acc_r += c[0] * c[3];
                    acc_g += c[1] * c[3];
                    acc_b += c[2] * c[3];
                    acc_a += c[3];
                }
            }
            let a = (acc_a * inv).clamp(0.0, 1.0);
            if a > 0.001 {
                let idx = ((y * size + x) * 4) as usize;
                out[idx] = ((acc_r * inv / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 1] = ((acc_g * inv / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[idx + 2] = ((acc_b * inv / a).clamp(0.0, 1.0) * 255.0).round() as u8;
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

fn cov(sd: f32, aa: f32) -> f32 {
    let t = ((0.5 * aa - sd) / aa).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blend(dst: [f32; 4], rgb: [u8; 3], alpha: f32) -> [f32; 4] {
    if alpha <= 0.0001 {
        return dst;
    }
    let src = to_f(rgb);
    let a = alpha + dst[3] * (1.0 - alpha);
    if a <= 0.0001 {
        return [0.0; 4];
    }
    [
        (src[0] * alpha + dst[0] * dst[3] * (1.0 - alpha)) / a,
        (src[1] * alpha + dst[1] * dst[3] * (1.0 - alpha)) / a,
        (src[2] * alpha + dst[2] * dst[3] * (1.0 - alpha)) / a,
        a,
    ]
}

/// Signed distance to a round-capped circular arc centered at angle `center_ang` with
/// half angular span `half_span` (radians), ring radius `ring_r`, and stroke half-width `half_w`.
fn sd_arc(x: f32, y: f32, ring_r: f32, center_ang: f32, half_span: f32, half_w: f32) -> f32 {
    let (s, c) = center_ang.sin_cos();
    // Rotate point so arc is symmetric around +X axis.
    let rx = x * c + y * s;
    let ry = (-x * s + y * c).abs();
    let (sh, ch) = half_span.sin_cos();
    let dist_to_centerline = if ry * ch > rx * sh {
        let dx = rx - ring_r * ch;
        let dy = ry - ring_r * sh;
        (dx * dx + dy * dy).sqrt()
    } else {
        ((rx * rx + ry * ry).sqrt() - ring_r).abs()
    };
    dist_to_centerline - half_w
}

/// Signed distance to a round-capped line segment from `(ax, ay)` to `(bx, by)`.
fn sd_segment(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, half_w: f32) -> f32 {
    let pax = x - ax;
    let pay = y - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt() - half_w
}

fn sample_sdf(x: f32, y: f32, aa: f32, visual: TrayVisual) -> [f32; 4] {
    let r = (x * x + y * y).sqrt();

    // Official circular dark disc (#11171a) + sleek slate outer rim (#344047)
    let disc_outer = 0.95;
    let disc_inner = 0.865;
    let disc_a = cov(r - disc_outer, aa);
    if disc_a <= 0.0001 {
        return [0.0; 4];
    }
    let rim_t = cov(disc_inner - r, aa);
    let bg_c = to_f([0x11, 0x17, 0x1a]);
    let rim_c = to_f([0x34, 0x40, 0x47]);
    let mut col = [
        bg_c[0] * (1.0 - rim_t) + rim_c[0] * rim_t,
        bg_c[1] * (1.0 - rim_t) + rim_c[1] * rim_t,
        bg_c[2] * (1.0 - rim_t) + rim_c[2] * rim_t,
        disc_a,
    ];

    if matches!(visual, TrayVisual::Error) {
        // Crisp round-capped red X matching overlay-common error state (#ff5f63)
        let e = 0.36;
        let sd1 = sd_segment(x, y, -e, -e, e, e, 0.085);
        let sd2 = sd_segment(x, y, -e, e, e, -e, 0.085);
        let x_a = cov(sd1.min(sd2), aa);
        return blend(col, [0xff, 0x5f, 0x63], x_a);
    }

    // Subtle slate circular track ring faithful to overlay.slint (#5060674a) so the 2 arcs read cleanly at all sizes
    let r_ring = 0.59;
    let track_half_w = 0.068;
    let track_a = cov((r - r_ring).abs() - track_half_w, aa) * 0.38;
    col = blend(col, [0x58, 0x66, 0x6e], track_a);

    let idle_grey = [0x94, 0xa0, 0xa8];
    let amber = [0xf2, 0xc2, 0x42];
    let red = [0xef, 0x44, 0x44];

    // Official 2-arc geometry from overlay.slint IndicatorView & icons.slint Ring:
    //   Long arc  : 302.7°..360° + 0°..105.9° = 163.2° span, centered at -65.7° (top-right)
    //   Short arc : 151.4°..257.3°            = 105.9° span, centered at +114.35° (bottom-left)
    // Saving uses 6 short amber spinner dashes.
    let (show_ring, ring_rgb, saving_dashes, spin_rad) = match visual {
        TrayVisual::Idle => (true, idle_grey, false, 0.0),
        TrayVisual::Replay { accent, frame } => (
            true,
            accent,
            false,
            ((frame % REPLAY_FRAMES) as f32 / REPLAY_FRAMES as f32) * TAU,
        ),
        TrayVisual::Saving { frame, .. } => (
            true,
            amber,
            true,
            ((frame % SAVING_FRAMES) as f32 / SAVING_FRAMES as f32) * TAU,
        ),
        TrayVisual::Recording { accent, replay, frame, .. } => (
            replay,
            accent,
            false,
            if replay {
                ((frame % REPLAY_FRAMES) as f32 / REPLAY_FRAMES as f32) * TAU
            } else {
                0.0
            },
        ),
        TrayVisual::Error => (false, idle_grey, false, 0.0),
    };

    if show_ring {
        let arc_half_w = 0.088;
        let min_sd = if saving_dashes {
            let step = TAU / 6.0;
            let half_span = (13.0f32).to_radians();
            let mut d = f32::INFINITY;
            for k in 0..6 {
                let center = -0.5 * PI + spin_rad + k as f32 * step;
                d = d.min(sd_arc(x, y, r_ring, center, half_span, arc_half_w));
            }
            d
        } else {
            let sd_long = sd_arc(
                x,
                y,
                r_ring,
                (-65.7f32).to_radians() + spin_rad,
                (81.6f32).to_radians(),
                arc_half_w,
            );
            let sd_short = sd_arc(
                x,
                y,
                r_ring,
                (114.35f32).to_radians() + spin_rad,
                (52.95f32).to_radians(),
                arc_half_w,
            );
            sd_long.min(sd_short)
        };
        let arc_a = cov(min_sd, aa);
        col = blend(col, ring_rgb, arc_a);
    }

    // Center glyph: pause bars, red recording dot, or crisp official center dot
    match visual {
        TrayVisual::Recording { paused: true, .. } => {
            let sd_l = sd_segment(x, y, -0.14, -0.19, -0.14, 0.19, 0.07);
            let sd_r = sd_segment(x, y, 0.14, -0.19, 0.14, 0.19, 0.07);
            let a = cov(sd_l.min(sd_r), aa);
            col = blend(col, amber, a);
        }
        TrayVisual::Recording { paused: false, .. } => {
            let a = cov(r - 0.23, aa);
            col = blend(col, red, a);
        }
        TrayVisual::Idle => {
            let a = cov(r - 0.21, aa);
            col = blend(col, idle_grey, a);
        }
        TrayVisual::Replay { accent, .. } => {
            let a = cov(r - 0.21, aa);
            col = blend(col, accent, a);
        }
        TrayVisual::Saving { .. } => {
            let a = cov(r - 0.21, aa);
            col = blend(col, amber, a);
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
