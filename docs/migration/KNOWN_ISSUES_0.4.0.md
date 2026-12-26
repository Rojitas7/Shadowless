# Known issues / follow-ups found during 0.4.0 RC validation

## GPU memory pressure and hardware decode (validate in 0.4.2)
- RC5 physical test + agent reproduction (2026-12-09): mpv log on the real NVIDIA GPU showed `CUDA: cuMemAlloc failed -> CUDA_ERROR_OUT_OF_MEMORY` / "Failed to allocate hw frames" while another Shadowless session and the desktop were using the GPU, and "NVDEC capabilities: format supported: no" for 10-bit H.264. mpv then walks nvdec -> nvdec-copy -> vaapi-copy -> vdpau-copy -> software (about 0.8 s).
- 0.4.0 makes that fallback safe (UI thread never blocks on libmpv; opaque cover; failure message) but it does NOT avoid the fallback or its cost. Not measured: switching clips while a GAME holds most of the GPU memory, CPU cost of software decode of 1440p/4K, `hwdec=auto-safe` vs `nvdec-copy` vs `no` for the editor preview.
- 0.4.2 requirement: a GPU-under-load validation (game running, rapid clip switching, several resolutions/codecs, hwdec policy decision, optional "preview uses software decode" setting). Evidence now: `~/.local/share/dev-artifacts/shadowless/rc6-prep-evidence/mpv-deadlock-session.log`.

## Possibly flaky test
- `ipc::core::tests::media_lifecycle::exports_stop_with_core` (crates/core, `tests/support/media_lifecycle.rs:117`) failed once (2026-12-09) in a workspace run while another cargo test run and a private-sway scenario were using the machine; it passed on the next clean full run (263 passed). Earlier handoffs also record one unidentified failure in ~183 runs. Treat as timing-sensitive under load until proven otherwise; do not "fix" by retrying blindly; investigate the deadline/poll in that support file.

## Audio groups in the editor (0.4.0 limits)
- Clips recorded WITHOUT a group map show a display-only guess (labelled "guessed from track names"); grouped/individual export needs the recorded map. A source recorded mixed with others in one stream ("one shared stream") has one control for the whole stream.
- Rust-composed audio notes (summary line, shared-stream note, "guessed" prefix) are not translated yet; Slint strings are (es only).

## Unresolved physical-validation issue: no audio layout written (RC6, real recording)
Exact Core warning (core.log, 2026-12-09 20:42, owner's Hyprland session):
`Shadowless: no audio layout written for Replay_2026-12-09_20-42-46.mp4: no layout was compiled at capture start (mixed audio, or the plan does not match the configured groups)`
The clip has 1 HEVC video + 2 AAC tracks. Not investigated (audio routing out of scope in RC7); the editor falls back to "guessed from track names". Investigate later with the group configuration (Settings > Audio) used at capture start.

## RC7 playback regression: ROOT CAUSE (found from RC7 diagnostic logs, fixed in source)
The Media Player/Quick Editor built the file path from the launch-time `--clips-dir` (`player::attach(clips_dir)` captured once) while the library list came from Core's EFFECTIVE folder (output_root applied in Settings > Storage). After the folder was changed, a listed clip was opened as `<old launch folder>/<name>` -> "No such file or directory". The `~` in the RC7 log was only the logger's $HOME redaction, not a real tilde path. Decoding/rendering were never involved; the RC7 hwdec retry was wasted on a missing file. Fix: `resolve_clip(effective_root, name)`; missing files are reported explicitly (no mpv load, no retry); literal `~` roots are refused. Core's own operations (probe, export, trash) already used its effective folder; Show in folder uses the effective root.

## Library enumeration is one game-folder level deep (evaluate in 0.4.1)
Core lists `clip.mp4` and `Game/clip.mp4` only (and the player/editor resolver enforces the same shape). A library root that holds recordings deeper (for example `~/Videos` containing `Shadowless/<Game>/clip.mp4`) shows only the shallow files. Workaround: pick the folder that directly holds the game folders. Not changed in 0.4.0 (no recursive indexing).
