//! Settings -> Audio -> Excluded applications. An excluded app is never recorded, in any mode; this is separate from
//! group separation (which only picks the track an included app lands on). Exclusions live in `audio_app_choices`
//! (`included: false`, also where migrated 0.3 exclusions land) and the older `app_audio_disabled` list.
use serde_json::{json, Map, Value};
use shadowless_client::{escape_setting, OWN_PLAYER_AUDIO_NAME};

fn unescape(raw: &str) -> String {
    let (mut out, bytes, mut i) = (Vec::new(), raw.as_bytes(), 0);
    while i < bytes.len() {
        match (bytes[i], raw.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => { out.push(byte); i += 3; }
            (b, _) => { out.push(b); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn choices(raw: &str) -> Map<String, Value> {
    let text = if raw.starts_with(['{', '[']) { raw.to_owned() } else { unescape(raw) };
    serde_json::from_str::<Value>(&text).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn disabled(raw: &str) -> Vec<String> {
    if raw.is_empty() || raw == "-" { return Vec::new(); }
    raw.split(',').map(unescape).filter(|s| !s.is_empty()).collect()
}

fn find<'a>(map: &'a Map<String, Value>, app: &str) -> Option<(&'a String, &'a Value)> {
    map.iter().find(|(name, _)| name.eq_ignore_ascii_case(app))
}

/// The excluded applications, in display order (the own player first when it is excluded).
pub fn excluded(choices_raw: &str, disabled_raw: &str) -> Vec<String> {
    let map = choices(choices_raw);
    let own_included = find(&map, OWN_PLAYER_AUDIO_NAME).is_some_and(|(_, c)| c["included"] == json!(true));
    let mut out: Vec<String> = if own_included { Vec::new() } else { vec![OWN_PLAYER_AUDIO_NAME.to_owned()] };
    let mut rest: Vec<String> = map.iter().filter(|(_, c)| c["included"] == json!(false)).map(|(n, _)| n.clone())
        .chain(disabled(disabled_raw)).collect();
    rest.sort_by_key(|n| n.to_ascii_lowercase());
    for name in rest {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) { out.push(name); }
    }
    out
}

/// New `(audio_app_choices, app_audio_disabled)` values after excluding or including `app`. The game flag is kept.
pub fn set_excluded(choices_raw: &str, disabled_raw: &str, app: &str, exclude: bool) -> (String, String) {
    let mut map = choices(choices_raw);
    let key = find(&map, app).map(|(name, _)| name.clone()).unwrap_or_else(|| app.to_owned());
    let game = map.get(&key).and_then(|c| c["game"].as_bool()).unwrap_or(false);
    map.insert(key, json!({ "game": game, "included": !exclude }));
    let list: Vec<String> = disabled(disabled_raw).into_iter().filter(|n| !n.eq_ignore_ascii_case(app)).collect();
    let list = if list.is_empty() { "-".to_owned() } else { list.iter().map(|n| escape_setting(n)).collect::<Vec<_>>().join(",") };
    (escape_setting(&Value::Object(map).to_string()), list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_player_is_excluded_until_explicitly_included_and_lists_merge() {
        assert_eq!(excluded("", ""), [OWN_PLAYER_AUDIO_NAME]);
        let migrated = r#"{"Shadowless player":{"game":false,"included":false},"Discord":{"game":false,"included":true},"Chromium":{"game":false,"included":false}}"#;
        assert_eq!(excluded(migrated, "chromium,Zoom"), [OWN_PLAYER_AUDIO_NAME, "Chromium", "Zoom"]);

        let (c, d) = set_excluded(migrated, "chromium,Zoom", "Chromium", false);
        assert_eq!(excluded(&c, &d), [OWN_PLAYER_AUDIO_NAME, "Zoom"]);
        let (c, d) = set_excluded(&c, &d, "shadowless PLAYER", false);
        assert_eq!(excluded(&c, &d), ["Zoom"]);
        let (c, d) = set_excluded(&c, &d, "Game.exe", true);
        assert_eq!(excluded(&c, &d), ["Game.exe", "Zoom"]);
        let (c, d) = set_excluded(&c, &d, "Zoom", false);
        assert_eq!((excluded(&c, &d), d.as_str()), (vec!["Game.exe".to_owned()], "-"));
        assert_eq!(choices(&c)["Discord"], json!({"game": false, "included": true}), "other choices are kept");
    }

    #[test]
    fn including_keeps_the_game_flag() {
        let (c, _) = set_excluded(r#"{"Fortnite":{"game":true,"included":false}}"#, "", "fortnite", false);
        assert_eq!(choices(&c)["Fortnite"], json!({"game": true, "included": true}));
    }
}
