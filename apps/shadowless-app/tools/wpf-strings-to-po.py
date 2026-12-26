#!/usr/bin/env python3
"""Recover the original WPF translations (src/Shadowless/Languages/Strings.<lang>.xaml) as gettext catalogs.

msgid = the English WPF text (the Slint `@tr("...")` source string), msgstr = the same key in the other language.
Existing hand-written entries in i18n/<lang>/LC_MESSAGES/shadowless-app.po are kept unless the WPF dictionary has the same msgid.
Usage: wpf-strings-to-po.py <Languages dir> <i18n dir>
"""
import re, sys, pathlib
from xml.etree import ElementTree as ET

X = "{http://schemas.microsoft.com/winfx/2006/xaml}Key"

def load(path):
    out = {}
    for el in ET.parse(path).getroot():
        key = el.get(X)
        if key and key.startswith("L.") and el.text is not None:
            out[key] = el.text
    return out

def esc(s):
    return s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")

def read_po(path):
    entries, mid = {}, None
    if not path.exists():
        return entries
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r'msgid "(.*)"$', line)
        if m: mid = m.group(1); continue
        m = re.match(r'msgstr "(.*)"$', line)
        if m and mid:
            entries[mid] = m.group(1); mid = None
    return entries

def main(lang_dir, i18n_dir):
    lang_dir, i18n_dir = pathlib.Path(lang_dir), pathlib.Path(i18n_dir)
    en = load(lang_dir / "Strings.en.xaml")
    for f in sorted(lang_dir.glob("Strings.*.xaml")):
        code = f.name.split(".")[1]
        if code == "en": continue
        tr = load(f)
        po = i18n_dir / code / "LC_MESSAGES" / "shadowless-app.po"
        entries = read_po(po)
        added = clashes = 0
        seen = {}
        for key, english in en.items():
            if not english.strip() or key not in tr or tr[key] == english: continue
            mid, mstr = esc(english), esc(tr[key])
            if mid in seen and seen[mid] != mstr: clashes += 1; continue
            seen[mid] = mstr
            if entries.get(mid) != mstr: added += 1
            entries[mid] = mstr
        po.parent.mkdir(parents=True, exist_ok=True)
        with po.open("w", encoding="utf-8") as out:
            out.write('msgid ""\nmsgstr ""\n"Content-Type: text/plain; charset=UTF-8\\n"\n"Language: %s\\n"\n\n' % code)
            for mid, mstr in entries.items():
                out.write('msgid "%s"\nmsgstr "%s"\n' % (mid, mstr))
        print(f"{code}: {len(entries)} entries, {added} new/changed, {clashes} duplicate-english clashes skipped")

if __name__ == "__main__":
    main(*sys.argv[1:3])
