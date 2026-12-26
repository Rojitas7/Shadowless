//! Engine-contract events (`gsr info: shadowless-engine-contract: <name>: <json>`), ENGINE_CONTRACT.md "Events".
//! Parsing is strict and bounded: unknown fields are ignored, wrong types, oversized lists, control characters,
//! relative paths or a trailing payload reject the whole event (the reader reports a degradation, never a guess).
use contracts::{DynamicAudioEvent, ReadyMode, TerminalInventory, TerminalKind, TerminalStem};
use serde_json::Value;
use std::path::PathBuf;

pub(crate) const PREFIX: &str = "gsr info: shadowless-engine-contract: ";
/// The contract bounds one inventory line (66 escaped spool paths + 66 titles) at 2 MiB on Linux.
pub(crate) const LINE_LIMIT: usize = 2 * 1024 * 1024;
const TEXT_LIMIT: usize = 4096;

pub(crate) enum Parsed {
    Event(DynamicAudioEvent),
    /// A contract event Core does not use (forward compatibility): ignore without degrading.
    Unknown,
    Invalid,
}

pub(crate) fn parse(line: &str) -> Parsed {
    let Some(rest) = line.strip_prefix(PREFIX) else { return Parsed::Invalid };
    let Some((name, payload)) = rest.split_once(": ") else { return Parsed::Invalid };
    let event = match name {
        "shadowless-audio-ready" => ready(payload),
        "shadowless-audio-recording-result" => terminal(payload, TerminalKind::Recording),
        "shadowless-audio-replay-finalized" => terminal(payload, TerminalKind::Replay),
        _ => return Parsed::Unknown,
    };
    event.map_or(Parsed::Invalid, Parsed::Event)
}

fn object(payload: &str) -> Option<serde_json::Map<String, Value>> {
    match serde_json::from_str::<Value>(payload).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    (text.len() <= TEXT_LIMIT && !text.chars().any(char::is_control)).then(|| text.to_owned())
}

fn absolute(value: &Value) -> Option<PathBuf> {
    let path = PathBuf::from(text(value)?);
    path.is_absolute().then_some(path)
}

fn ready(payload: &str) -> Option<DynamicAudioEvent> {
    let map = object(payload)?;
    let mode = match map.get("mode")?.as_str()? {
        "replay" => ReadyMode::Replay,
        "both" => ReadyMode::Both,
        "recording" => ReadyMode::Recording,
        _ => return None,
    };
    Some(DynamicAudioEvent::Ready { mode, spool: absolute(map.get("spool")?)? })
}

fn terminal(payload: &str, kind: TerminalKind) -> Option<DynamicAudioEvent> {
    let map = object(payload)?;
    let path = match map.get("path")? {
        Value::Null => None,
        value => Some(absolute(value)?),
    };
    let streams = u32::try_from(map.get("streams")?.as_u64()?).ok()?;
    let success = map.get("success")?.as_bool()?;
    let reason = match map.get("reason")? {
        Value::Null => None,
        value => Some(text(value)?),
    };
    let stems_value = map.get("stems")?.as_array()?;
    let omitted_value = map.get("omitted")?.as_array()?;
    if stems_value.len() > contracts::TERMINAL_MAX_STEMS || omitted_value.len() > contracts::TERMINAL_MAX_OMITTED {
        return None;
    }
    let mut stems = Vec::with_capacity(stems_value.len());
    for stem in stems_value {
        let stem = stem.as_object()?;
        stems.push(TerminalStem {
            index: u32::try_from(stem.get("index")?.as_u64()?).ok()?,
            title: text(stem.get("title")?)?,
            spool: match stem.get("spool")? {
                Value::Null => None,
                value => Some(absolute(value)?),
            },
            packets: stem.get("packets")?.as_u64()?,
            duration_us: stem.get("duration_us")?.as_u64()?,
            status: text(stem.get("status")?)?,
        });
    }
    let mut omitted = Vec::with_capacity(omitted_value.len());
    for entry in omitted_value {
        let entry = entry.as_object()?;
        omitted.push((text(entry.get("title")?)?, text(entry.get("reason")?)?));
    }
    let additional_omissions = map.get("additional_omissions")?.as_u64()?;
    // A success must name its output; a failure may precede path assignment.
    if success && path.is_none() {
        return None;
    }
    Some(DynamicAudioEvent::Terminal(Box::new(TerminalInventory {
        kind, path, streams, success, reason, stems, omitted, additional_omissions,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(name: &str, payload: &str) -> Parsed {
        parse(&format!("{PREFIX}{name}: {payload}"))
    }

    const OK: &str = r#"{"path":"/c/r.mkv","streams":2,"success":true,"reason":null,"stems":[{"index":1,"title":"PC","spool":null,"packets":1,"duration_us":5,"status":"included","reason":null}],"omitted":[],"additional_omissions":0}"#;

    #[test]
    fn strict_bounded_parsing() {
        assert!(matches!(event("shadowless-audio-ready", r#"{"mode":"both","spool":"/s","extra":1}"#),
            Parsed::Event(DynamicAudioEvent::Ready { mode: ReadyMode::Both, .. })));
        assert!(matches!(event("shadowless-audio-recording-result", OK), Parsed::Event(DynamicAudioEvent::Terminal(_))));
        assert!(matches!(event("shadowless-audio-future-event", "{}"), Parsed::Unknown));
        for (name, payload) in [
            ("shadowless-audio-ready", r#"{"mode":"live","spool":"/s"}"#),
            ("shadowless-audio-ready", r#"{"mode":"replay","spool":"s"}"#),
            ("shadowless-audio-ready", "{\"mode\":\"replay\",\"spool\":\"/s\\n\"}"),
            ("shadowless-audio-ready", r#"{"mode":"replay","spool":"/s"} trailing"#),
            ("shadowless-audio-ready", r#"{"mode":"replay"}"#),
            ("shadowless-audio-ready", "[]"),
            ("shadowless-audio-recording-result", &OK.replace(r#""path":"/c/r.mkv""#, r#""path":null"#)),
            ("shadowless-audio-recording-result", &OK.replace(r#""streams":2"#, r#""streams":-1"#)),
            ("shadowless-audio-recording-result", &OK.replace(r#""packets":1"#, r#""packets":"1""#)),
            ("shadowless-audio-recording-result", &OK.replace(r#","additional_omissions":0"#, "")),
        ] {
            assert!(matches!(event(name, payload), Parsed::Invalid), "{payload}");
        }
        let stem = r#"{"index":1,"title":"t","spool":null,"packets":1,"duration_us":1,"status":"included","reason":null}"#;
        let stems = vec![stem; contracts::TERMINAL_MAX_STEMS + 1].join(",");
        let oversized = format!(r#"{{"path":"/c/r.mkv","streams":2,"success":true,"reason":null,"stems":[{stems}],"omitted":[],"additional_omissions":0}}"#);
        assert!(matches!(event("shadowless-audio-replay-finalized", &oversized), Parsed::Invalid));
        // A failure before path assignment is a valid terminal event (it can never confirm a save).
        let failure = r#"{"path":null,"streams":0,"success":false,"reason":"start-failed","stems":[],"omitted":[],"additional_omissions":0}"#;
        assert!(matches!(event("shadowless-audio-replay-finalized", failure), Parsed::Event(_)));
    }
}
