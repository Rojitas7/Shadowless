#!/usr/bin/env python3
"""Imports the ORIGINAL Windows translations (src/Shadowless/Languages/Strings.<lang>.xaml)
into the Slint app's gettext catalogs for every string whose meaning matches an existing key.
Strings with no Windows counterpart are left out (they fall back to English) instead of being
machine-translated. Edit MAP to extend; re-run is idempotent. Spanish is hand-maintained."""
import html, pathlib, re

ROOT = pathlib.Path(__file__).resolve().parents[2]
LANGS = ["de", "fr", "ja", "ko", "pl", "pt", "ru", "uk", "zh"]
# Slint msgid -> Windows resource key (same meaning, same placeholders).
MAP = {
    "Settings": "L.Settings",
    "Cancel": "L.Library.Cancel",
    "Start": "L.Library.Start",
    "End": "L.Library.End",
    "Trim": "L.Library.Trim",
    "Video codec": "L.Library.VideoCodec",
    "Start recording": "L.Capture.StartRecording",
    "Recording paused": "L.Status.RecordingPaused",
    "Recording started": "L.Notify.RecordingStartedTitle",
    "Frames per second": "L.Video.FrameRate",
    "Per-app audio": "L.Audio.PerAppRouting",
}

def load(lang):
    text = (ROOT / f"src/Shadowless/Languages/Strings.{lang}.xaml").read_text(encoding="utf-8")
    return {m.group(1): html.unescape(m.group(2)) for m in re.finditer(r'<sys:String x:Key="([^"]+)"[^>]*>(.*?)</sys:String>', text, re.S)}

def quote(s):
    return s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")

for lang in LANGS:
    strings = load(lang)
    out = ['msgid ""', f'msgstr "Content-Type: text/plain; charset=UTF-8\\nLanguage: {lang}\\n"', ""]
    for msgid, key in MAP.items():
        if key in strings and strings[key].strip():
            out += [f'msgid "{quote(msgid)}"', f'msgstr "{quote(strings[key])}"', ""]
    folder = ROOT / f"apps/shadowless-app/i18n/{lang}/LC_MESSAGES"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "shadowless-app.po").write_text("\n".join(out), encoding="utf-8")
    print(lang, sum(1 for l in out if l.startswith("msgid")) - 1, "strings")
