//! evdev code -> input id mapping and the pure device-state machine (no OS access: testable anywhere).
use crate::types::InputEvent;
use std::collections::{BTreeSet, HashMap};

// Fixed evdev code -> input id table (privacy allowlist by construction: no other code ever maps).
// Ported verbatim from linux/overlays/input/source/evdev_keymap.cpp; codes from <linux/input-event-codes.h>.
const TABLE: &[(u16, &str)] = &[
    (30, "key.a"), // KEY_A
    (48, "key.b"), // KEY_B
    (46, "key.c"), // KEY_C
    (32, "key.d"), // KEY_D
    (18, "key.e"), // KEY_E
    (33, "key.f"), // KEY_F
    (34, "key.g"), // KEY_G
    (35, "key.h"), // KEY_H
    (23, "key.i"), // KEY_I
    (36, "key.j"), // KEY_J
    (37, "key.k"), // KEY_K
    (38, "key.l"), // KEY_L
    (50, "key.m"), // KEY_M
    (49, "key.n"), // KEY_N
    (24, "key.o"), // KEY_O
    (25, "key.p"), // KEY_P
    (16, "key.q"), // KEY_Q
    (19, "key.r"), // KEY_R
    (31, "key.s"), // KEY_S
    (20, "key.t"), // KEY_T
    (22, "key.u"), // KEY_U
    (47, "key.v"), // KEY_V
    (17, "key.w"), // KEY_W
    (45, "key.x"), // KEY_X
    (21, "key.y"), // KEY_Y
    (44, "key.z"), // KEY_Z
    (11, "key.0"), // KEY_0
    (2, "key.1"), // KEY_1
    (3, "key.2"), // KEY_2
    (4, "key.3"), // KEY_3
    (5, "key.4"), // KEY_4
    (6, "key.5"), // KEY_5
    (7, "key.6"), // KEY_6
    (8, "key.7"), // KEY_7
    (9, "key.8"), // KEY_8
    (10, "key.9"), // KEY_9
    (59, "key.f1"), // KEY_F1
    (60, "key.f2"), // KEY_F2
    (61, "key.f3"), // KEY_F3
    (62, "key.f4"), // KEY_F4
    (63, "key.f5"), // KEY_F5
    (64, "key.f6"), // KEY_F6
    (65, "key.f7"), // KEY_F7
    (66, "key.f8"), // KEY_F8
    (67, "key.f9"), // KEY_F9
    (68, "key.f10"), // KEY_F10
    (87, "key.f11"), // KEY_F11
    (88, "key.f12"), // KEY_F12
    (1, "key.esc"), // KEY_ESC
    (15, "key.tab"), // KEY_TAB
    (58, "key.caps"), // KEY_CAPSLOCK
    (28, "key.enter"), // KEY_ENTER
    (57, "key.space"), // KEY_SPACE
    (14, "key.backspace"), // KEY_BACKSPACE
    (41, "key.grave"), // KEY_GRAVE
    (12, "key.minus"), // KEY_MINUS
    (13, "key.equal"), // KEY_EQUAL
    (26, "key.lbracket"), // KEY_LEFTBRACE
    (27, "key.rbracket"), // KEY_RIGHTBRACE
    (43, "key.backslash"), // KEY_BACKSLASH
    (39, "key.semicolon"), // KEY_SEMICOLON
    (40, "key.apostrophe"), // KEY_APOSTROPHE
    (51, "key.comma"), // KEY_COMMA
    (52, "key.period"), // KEY_DOT
    (53, "key.slash"), // KEY_SLASH
    (42, "key.lshift"), // KEY_LEFTSHIFT
    (54, "key.rshift"), // KEY_RIGHTSHIFT
    (29, "key.lctrl"), // KEY_LEFTCTRL
    (97, "key.rctrl"), // KEY_RIGHTCTRL
    (56, "key.lalt"), // KEY_LEFTALT
    (100, "key.ralt"), // KEY_RIGHTALT
    (103, "key.up"), // KEY_UP
    (108, "key.down"), // KEY_DOWN
    (105, "key.left"), // KEY_LEFT
    (106, "key.right"), // KEY_RIGHT
    (272, "mouse.left"), // BTN_LEFT
    (273, "mouse.right"), // BTN_RIGHT
    (274, "mouse.middle"), // BTN_MIDDLE
    (275, "mouse.back"), // BTN_SIDE
    (276, "mouse.forward"), // BTN_EXTRA
    (304, "pad.south"), // BTN_SOUTH
    (305, "pad.east"), // BTN_EAST
    (308, "pad.west"), // BTN_WEST
    (307, "pad.north"), // BTN_NORTH
    (310, "pad.l1"), // BTN_TL
    (311, "pad.r1"), // BTN_TR
    (312, "pad.l2"), // BTN_TL2
    (313, "pad.r2"), // BTN_TR2
    (317, "pad.l3"), // BTN_THUMBL
    (318, "pad.r3"), // BTN_THUMBR
    (314, "pad.select"), // BTN_SELECT
    (315, "pad.start"), // BTN_START
    (316, "pad.mode"), // BTN_MODE
];

/// Identifier for an evdev key/button code, or `None` (only allowlisted keyboard/mouse/pad codes map).
pub fn key_id(code: u16) -> Option<&'static str> {
    TABLE.iter().find(|(c, _)| *c == code).map(|(_, id)| *id)
}

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;
pub const SYN_REPORT: u16 = 0;
pub const SYN_DROPPED: u16 = 3;
pub const REL_WHEEL: u16 = 8;
pub const ABS_Z: u16 = 2;
pub const ABS_RZ: u16 = 5;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawEvent {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

/// Range of the two analog triggers; a trigger counts as pressed past the half-way point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerRanges {
    pub left: (i32, i32),
    pub right: (i32, i32),
}
impl Default for TriggerRanges {
    fn default() -> Self {
        TriggerRanges { left: (0, 255), right: (0, 255) }
    }
}

/// Per-device held sets. `digital` and `analog` are tracked separately so a button and a trigger that map to
/// the same id (pad.l2) do not release each other.
#[derive(Default)]
pub struct DeviceState {
    digital: BTreeSet<String>,
    analog: BTreeSet<String>,
    held: BTreeSet<String>,
    dropped: bool,
    pub ranges: TriggerRanges,
}

/// Aggregates edges over all devices: an id is "down" while any device holds it, and an event is emitted only
/// when the aggregate changes. Only ids in the allowlist are ever emitted.
pub struct Aggregator {
    allow: BTreeSet<String>,
    counts: HashMap<String, i32>,
}

impl Aggregator {
    pub fn new(allow: BTreeSet<String>) -> Aggregator {
        Aggregator { allow, counts: HashMap::new() }
    }

    fn edge(&mut self, dev: &mut DeviceState, id: &str, down: bool, analog: bool, now: i64, out: &mut Vec<InputEvent>) {
        if id.is_empty() || !self.allow.contains(id) {
            return;
        }
        let states = if analog { &mut dev.analog } else { &mut dev.digital };
        if down {
            states.insert(id.to_owned());
        } else {
            states.remove(id);
        }
        let held = dev.digital.contains(id) || dev.analog.contains(id);
        if dev.held.contains(id) == held {
            return;
        }
        if held {
            dev.held.insert(id.to_owned());
        } else {
            dev.held.remove(id);
        }
        let previous = self.counts.get(id).copied().unwrap_or(0);
        let current = previous + if held { 1 } else { -1 };
        if current != 0 {
            self.counts.insert(id.to_owned(), current);
        } else {
            self.counts.remove(id);
        }
        if (previous == 0) != (current == 0) {
            out.push(InputEvent { id: id.to_owned(), down: current != 0, t_ms: now });
        }
    }

    /// Releases everything a device holds (device removed, source stopped, or events were dropped).
    pub fn release(&mut self, dev: &mut DeviceState, now: i64, out: &mut Vec<InputEvent>) {
        dev.digital.clear();
        dev.analog.clear();
        let held: Vec<String> = dev.held.iter().cloned().collect();
        for id in held {
            self.edge(dev, &id, false, false, now, out);
        }
    }

    /// Feeds one raw event. `snapshot` returns the device's currently held keys/axes and is only called after a
    /// `SYN_DROPPED` has been closed by the next `SYN_REPORT` (the kernel's documented resync protocol).
    pub fn process(
        &mut self,
        dev: &mut DeviceState,
        event: RawEvent,
        now: i64,
        snapshot: &mut dyn FnMut() -> Vec<RawEvent>,
        out: &mut Vec<InputEvent>,
    ) {
        if event.kind == EV_SYN && event.code == SYN_DROPPED {
            dev.dropped = true;
            self.release(dev, now, out);
            return;
        }
        if dev.dropped {
            if event.kind == EV_SYN && event.code == SYN_REPORT {
                dev.dropped = false;
                for raw in snapshot() {
                    self.process(dev, raw, now, &mut Vec::new, out);
                }
            }
            return;
        }
        match (event.kind, event.code) {
            (EV_KEY, code) if event.value == 0 || event.value == 1 => {
                if let Some(id) = key_id(code) {
                    self.edge(dev, id, event.value == 1, false, now, out);
                }
            }
            (EV_REL, REL_WHEEL) if event.value != 0 => {
                let id = if event.value > 0 { "mouse.wheelup" } else { "mouse.wheeldown" };
                self.edge(dev, id, true, false, now, out);
                self.edge(dev, id, false, false, now, out);
            }
            (EV_ABS, ABS_HAT0X) => {
                self.edge(dev, "pad.dpad.left", event.value < 0, true, now, out);
                self.edge(dev, "pad.dpad.right", event.value > 0, true, now, out);
            }
            (EV_ABS, ABS_HAT0Y) => {
                self.edge(dev, "pad.dpad.up", event.value < 0, true, now, out);
                self.edge(dev, "pad.dpad.down", event.value > 0, true, now, out);
            }
            (EV_ABS, code @ (ABS_Z | ABS_RZ)) => {
                let left = code == ABS_Z;
                let (min, max) = if left { dev.ranges.left } else { dev.ranges.right };
                let (min, max) = (i64::from(min), i64::from(max));
                let pressed = max > min && (i64::from(event.value) - min) * 2 > max - min;
                self.edge(dev, if left { "pad.l2" } else { "pad.r2" }, pressed, true, now, out);
            }
            _ => {}
        }
    }
}
