use serde::{Deserialize, Serialize};
use std::path::Path;

pub const OVERLAY_FRAME_LIMIT: usize = 48 * 1024;

/// The 0.3 Linux scene format. Geometry is relative to the capture canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayScene {
    pub version: u8,
    pub enabled: bool,
    /// Topmost layer first.
    pub layers: Vec<OverlayLayer>,
}

impl Default for OverlayScene {
    fn default() -> Self {
        Self { version: 1, enabled: false, layers: Vec::new() }
    }
}

impl OverlayScene {
    pub const MAX_LAYERS: usize = 16;

    pub fn normalize(&mut self) -> Result<(), &'static str> {
        if self.version != 1 || self.layers.len() > Self::MAX_LAYERS {
            return Err("Invalid capture overlay scene version or layer count.");
        }
        let mut ids = std::collections::HashSet::new();
        for layer in &mut self.layers {
            if layer.id.is_empty() || layer.id.len() > 128 || !ids.insert(&layer.id) {
                return Err("Invalid or duplicate capture overlay ID.");
            }
            if !OverlayLayer::supports(&layer.path) {
                return Err("Choose a supported local image or GIF.");
            }
            if [layer.x, layer.y, layer.width, layer.height].iter().any(|v| !v.is_finite()) {
                return Err("Invalid capture overlay geometry.");
            }
            layer.width = layer.width.clamp(0.01, 1.0);
            layer.height = layer.height.clamp(0.01, 1.0);
            layer.x = layer.x.clamp(0.0, 1.0 - layer.width);
            layer.y = layer.y.clamp(0.0, 1.0 - layer.height);
            layer.opacity = layer.opacity.clamp(0, 100);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayLayer {
    pub id: String,
    pub path: String,
    pub enabled: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub opacity: i32,
}

impl OverlayLayer {
    pub fn supports(path: &str) -> bool {
        let file = Path::new(path);
        file.is_absolute() && path.len() <= 4096 && !path.chars().any(char::is_control)
            && file.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
                ["png", "jpg", "jpeg", "bmp", "webp", "gif", "mp4", "webm", "mov", "mkv"]
                    .iter().any(|suffix| ext.eq_ignore_ascii_case(suffix))
            })
    }
}
