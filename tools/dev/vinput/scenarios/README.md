Real-input scenarios for `ui-session.sh` (private headless sway, synthetic clips only).
Needs in the work dir: `sway.conf` with `output HEADLESS-1 resolution 1100x700 position 0 0` and
`bindsym Mod1+z exec <core-bin> req <workdir>/sock/core.sock "shortcut toggle-overlay"`, plus `clips/test.mp4`
(20 s, 2 audio streams) or `clips/long.mp4` (240 s 1080p60, for the export cases).
Run: `SHADOWLESS_WT=<worktree> APP_ARGS="--layer --resident" ui-session.sh <workdir> editor:<clip> <scenario>`.
Coordinates are for the 1100x700 overlay. A teardown while an export runs leaves its ffmpeg orphaned (see HANDOFF).
- qe-hide-session.txt: trim, zoom, audio checkbox, Alt+Z hide, Alt+Z show; state must be identical.
- qe-hide-export.txt: re-encode export, hide, reopen mid-export, hide, reopen after completion.
- qe-hide-cancel.txt: export, hide/show, Cancel from the modal card.

- rc3-*.txt: RC3 evidence scenarios. REMEMBER to export SHADOWLESS_WT and APP_ARGS="--layer --resident" in the SAME shell call (without APP_ARGS the app runs as a tiled window, not the overlay). `vin ... grim FILE` screenshots while the virtual pointer is still held (needed for hover states).
