# Shadowless 0.4.0-dev status (2026-12-08, late)
Validated by owner (physical): Alt+Z via portal → Core; replay, save, playback of clips.
Implemented and verified in a private test desktop (not the real compositor): V3 overlay (indicator, toasts A/B/C/D, fullscreen menu created only while open), save sound, live settings, reconnect.
Implemented + synthetic only: Windows items (settings persistence, game detection, multitrack plan gate; cross-compile only), multitrack playback guard, key-capture widget.
Stored but not enforceable on Linux: replay size limit (GSR is time-based).
Pending physical validation: Alt+F10, Alt+F9, Ctrl+Shift+F10; custom shortcut capture; real multitrack clip; saved toast + sound on the real screen; restore token without picker; overlay over a fullscreen game; 15 min buffer memory.
Indicator: no "0.3.9" exists; Linux Qt 0.3.7/0.3.8 port in use; see docs/design/legacy-indicators-comparison.html (owner to confirm which original).
In progress: per-game folders (DUO job gamefold).
Details: docs/migration/FEATURE_MATRIX.md, HANDOFF.md.
