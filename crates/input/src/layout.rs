use crate::types::{valid_input_id, valid_layout_id, InputId};
use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_ELEMENTS: usize = 200;
const MAX_LAYOUT_BYTES: usize = 256 * 1024;
/// Built-in layout ids in dropdown order. "none" (no overlay) is not a layout.
pub const BUILTIN_LAYOUT_IDS: [&str; 5] = ["qwerty", "qwerty-full", "arrows", "azerty", "dualsense"];

const SHAPES: [&str; 6] = ["round", "circle", "mouseBody", "mouseLeft", "mouseRight", "padBody"];

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutElement {
    /// Empty for decoration (mouse/pad body).
    pub id: InputId,
    pub label: String,
    pub shape: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Linux key/button code, `None` when not applicable (e.g. hat directions).
    pub evdev: Option<i32>,
    /// Windows scan code (0xE000 | code for extended keys).
    pub win: Option<i32>,
    /// Windows virtual key (mouse buttons only).
    pub vk: Option<i32>,
    /// Gamepad hat condition, e.g. `ABS_HAT0X<0`.
    pub hat: String,
}

impl LayoutElement {
    pub fn interactive(&self) -> bool {
        !self.id.is_empty()
    }
}

/// A peripheral overlay description (schema 1). Pure data: the same JSON serves Linux and Windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub id: String,
    pub name: String,
    /// `gameplay`, `full` or `pad`.
    pub scope: String,
    pub width: f64,
    pub height: f64,
    pub elements: Vec<LayoutElement>,
}

fn text(o: &Value, key: &str) -> String {
    o.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}
fn code(o: &Value, key: &str) -> Option<i32> {
    o.get(key).and_then(Value::as_f64).filter(|v| v.fract() == 0.0 && v.abs() < 1e9).map(|v| v as i32)
}

impl Layout {
    pub fn from_json(json: &Value) -> Result<Layout, String> {
        if json.get("schema").and_then(Value::as_i64) != Some(1) {
            return Err("unsupported layout schema".into());
        }
        let id = text(json, "id");
        let name = text(json, "name");
        let scope = text(json, "scope");
        if !valid_layout_id(&id) || id == "none" {
            return Err("invalid layout id".into());
        }
        if name.is_empty() || name.chars().count() > 80 {
            return Err("invalid layout name".into());
        }
        if !["gameplay", "full", "pad"].contains(&scope.as_str()) {
            return Err("invalid layout scope".into());
        }
        let width = json.get("width").and_then(Value::as_f64).unwrap_or(0.0);
        let height = json.get("height").and_then(Value::as_f64).unwrap_or(0.0);
        if !(width.is_finite() && height.is_finite()) || width < 1.0 || height < 1.0 || width > 100.0 || height > 100.0 {
            return Err("invalid layout size".into());
        }
        let items = json.get("elements").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if items.is_empty() || items.len() > MAX_ELEMENTS {
            return Err("invalid element count".into());
        }
        let mut seen = BTreeSet::new();
        let mut elements = Vec::with_capacity(items.len());
        for o in items {
            let element = LayoutElement {
                id: text(o, "id"),
                label: text(o, "label"),
                shape: text(o, "shape"),
                x: o.get("x").and_then(Value::as_f64).unwrap_or(-1.0),
                y: o.get("y").and_then(Value::as_f64).unwrap_or(-1.0),
                w: o.get("w").and_then(Value::as_f64).unwrap_or(0.0),
                h: o.get("h").and_then(Value::as_f64).unwrap_or(0.0),
                evdev: code(o, "evdev"),
                win: code(o, "win"),
                vk: code(o, "vk"),
                hat: text(o, "hat"),
            };
            if !SHAPES.contains(&element.shape.as_str()) {
                return Err("unknown element shape".into());
            }
            let finite = [element.x, element.y, element.w, element.h].iter().all(|v| v.is_finite());
            if !finite
                || element.x < 0.0
                || element.y < 0.0
                || element.w <= 0.0
                || element.h <= 0.0
                || element.x + element.w > width + 1e-6
                || element.y + element.h > height + 1e-6
            {
                return Err("element outside the layout bounds".into());
            }
            if element.label.chars().count() > 8 {
                return Err("label too long".into());
            }
            if element.interactive() {
                if !valid_input_id(&element.id) {
                    return Err(format!("invalid input id: {}", element.id));
                }
                if !seen.insert(element.id.clone()) {
                    return Err(format!("duplicate input id: {}", element.id));
                }
            }
            elements.push(element);
        }
        if seen.is_empty() {
            return Err("layout has no inputs".into());
        }
        Ok(Layout { id, name, scope, width, height, elements })
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Layout, String> {
        if bytes.len() > MAX_LAYOUT_BYTES {
            return Err("layout file too large".into());
        }
        let json: Value = serde_json::from_slice(bytes).map_err(|_| "layout is not valid JSON".to_string())?;
        if !json.is_object() {
            return Err("layout is not valid JSON".into());
        }
        Layout::from_json(&json)
    }

    pub fn load(path: &std::path::Path) -> Result<Layout, String> {
        let meta = std::fs::metadata(path).map_err(|_| format!("cannot open layout {}", path.display()))?;
        if meta.len() as usize > MAX_LAYOUT_BYTES {
            return Err("layout file too large".into());
        }
        Layout::from_slice(&std::fs::read(path).map_err(|_| format!("cannot open layout {}", path.display()))?)
    }

    pub fn builtin(id: &str) -> Result<Layout, String> {
        let bytes: &str = match id {
            "qwerty" => include_str!("../layouts/qwerty.json"),
            "qwerty-full" => include_str!("../layouts/qwerty-full.json"),
            "arrows" => include_str!("../layouts/arrows.json"),
            "azerty" => include_str!("../layouts/azerty.json"),
            "dualsense" => include_str!("../layouts/dualsense.json"),
            _ => return Err("unknown built-in layout".into()),
        };
        Layout::from_slice(bytes.as_bytes())
    }

    /// The only ids a source may emit for this layout.
    pub fn allowlist(&self) -> BTreeSet<InputId> {
        self.elements.iter().filter(|e| e.interactive()).map(|e| e.id.clone()).collect()
    }

    /// Typing-capable layouts record text-like key sequences; the UI warns before enabling them.
    pub fn records_typing_keys(&self) -> bool {
        self.scope == "full"
    }

    /// Flat geometry for renderers without this crate (the overlay process): `id|label|shape|x|y|w|h` per element,
    /// `;`-separated, in layout units. Separators and quotes never appear inside a field.
    pub fn compact(&self) -> String {
        let clean = |t: &str| t.chars().filter(|c| !matches!(c, '|' | ';' | '"' | '\\') && !c.is_control()).collect::<String>();
        self.elements.iter().map(|e| format!("{}|{}|{}|{}|{}|{}|{}", clean(&e.id), clean(&e.label), clean(&e.shape), e.x, e.y, e.w, e.h))
            .collect::<Vec<_>>().join(";")
    }
}
