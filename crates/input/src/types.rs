use std::collections::BTreeSet;

pub type InputId = String;

/// One edge of a key, button or pad control. `t_ms` is on the shared monotonic clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputEvent {
    pub id: InputId,
    pub down: bool,
    pub t_ms: i64,
}

pub fn is_known_prefix(id: &str) -> bool {
    id.starts_with("key.") || id.starts_with("mouse.") || id.starts_with("pad.")
}

/// Which identifiers are currently held. Ordered so serialisation is deterministic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    down: BTreeSet<InputId>,
}

impl InputState {
    pub fn apply(&mut self, event: &InputEvent) {
        if event.id.is_empty() {
            return;
        }
        if event.down {
            self.down.insert(event.id.clone());
        } else {
            self.down.remove(&event.id);
        }
    }
    pub fn is_down(&self, id: &str) -> bool {
        self.down.contains(id)
    }
    pub fn pressed(&self) -> impl Iterator<Item = &InputId> {
        self.down.iter()
    }
    pub fn clear(&mut self) {
        self.down.clear();
    }
    pub fn len(&self) -> usize {
        self.down.len()
    }
    pub fn is_empty(&self) -> bool {
        self.down.is_empty()
    }
}

/// Matches `^(key|mouse|pad)\.[a-z0-9]+(\.[a-z0-9]+)*$` (hand-rolled: no regex dependency).
pub(crate) fn valid_input_id(id: &str) -> bool {
    let mut parts = id.split('.');
    matches!(parts.next(), Some("key" | "mouse" | "pad"))
        && {
            let rest: Vec<&str> = parts.collect();
            !rest.is_empty() && rest.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        }
}

/// Matches `^[a-z0-9]+(-[a-z0-9]+)*$`.
pub(crate) fn valid_layout_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

/// Common millisecond clock for sources and recorders (monotonic, never 0 so "unset" stays distinguishable).
pub fn monotonic_ms() -> i64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64 + 1000
}
