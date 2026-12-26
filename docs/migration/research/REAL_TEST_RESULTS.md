# Real GSR + portal + overlay test, 0.4.0-dev Linux bundle (2026-12-07 21:19-21:21, owner present)

Environment: owner's Hyprland session, real `gpu-screen-recorder` (system package), xdg-desktop-portal-hyprland, NVIDIA GTX 1650. Runner: `tools/real-test/real-run.sh` with the bundle built by `tools/dev/build-dev-linux.sh` (Core `serve --backend gsr --audio none`). Isolation: own data/config/token dirs (`~/.local/share/shadowless-dev-test`, 0700), runtime dir `$XDG_RUNTIME_DIR/shadowless-dev`, video only (no microphone, no audio source), no sudo, stable Shadowless not running and its directories untouched. Preflight aborts on any running recorder/stable instance.

| Check | Result | Evidence |
| --- | --- | --- |
| Replay start through portal | pass | owner chose the source in ONE picker; overlay snapshot `replay on` |
| Real clip saved | pass | h264 1920x1080, 332 frames, 11.07 s (buffer had only been filling ~15 s of warm-up); full ffmpeg decode, no errors |
| Library via Core | pass | `library total=1 ...` page reply |
| Replay length change | pass | `set replay_secs 20` stored, Core restarted, second clip 21.1 s (applies at Core restart for GSR) |
| Restore token persistence | pass | after Core restart replay started with no picker (owner confirmed a single picker for the whole run); token file `0600`, 22 bytes, in the dev token dir only |
| Clean shutdown | pass | no `shadowless-*`/GSR process left after `down` |
| Overlay | pass (owner saw it) | `Replay` indicator and `Clip saved` toast on save; resident without the UI (verified in private sway: UI killed, indicator stays; Core restarted, overlay reconnected) |
| Focus | **not conclusively verified** | layer-shell surface requests no keyboard focus in passive mode; owner "thinks" no focus loss while watching a stream; `hyprctl activewindow` changed during the run but the owner was interacting (picker/Discord), so it cannot be attributed |
| Open/close UI without stopping replay | pass (private desktop) | UI process killed, overlay feed still `replay on`; Core socket still served |
| Play the real clip in shadowless-app | partial | app opened the real 1080p h264 clip under libmpv in the private desktop without error/crash; frames were NOT inspected (private content). Visual playback verified earlier with a synthetic clip |

Not covered: audio (deliberately off), per-app capture, KDE/GNOME, game capture, long runs, recorder crash/recovery on real GSR, token revocation. Portal consent is not an administrative password: no privilege prompt appeared.
