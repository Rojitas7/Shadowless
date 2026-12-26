# RC4 physical-test corrections (2026-12-09), source after commit b172d80

Found by the owner on the real Hyprland session. 0.4.0 feature freeze kept; nothing here is 0.5.0 work. The RC4 bundle on disk is
UNCHANGED (still 6b8327b); these fixes go into the next candidate only after the owner reviews the report.

## 1. Fixed audio groups (Game, Chat, Music, Microphone, PC)
- Settings > Audio: the "New group name" input and add button are gone. `audio_groups::apply("add-group")` is refused with a plain
  message, so no other path can create groups either.
- Data model is unchanged: groups are semantic labels, sources (apps, microphone, system) are assigned to them manually, and the physical
  track count (Combined / Individual, backend limit) is still computed by `GroupSet::compile`. Fixed groups restrict nothing there.
  PC keeps the System source, i.e. all system audio that no other group claims (the fallback). No automatic classification (0.4.1).
- Existing configurations with custom groups: loaded as before. Their sources stay assigned, they keep their own named track in NEW
  recordings, and they remain editable and removable (button now "Remove legacy group"). Removing one never drops a source: it simply
  becomes unassigned and is captured by PC (System). Nothing is rewritten at startup, no migration step runs.
- Historical clips: the track names live in the clip's own metadata (written at recording time); the Settings UI is not involved when a clip
  is read or edited, so clips recorded with custom groups open, play and export exactly as before.
- Tests: `groups_cannot_be_created_but_a_legacy_custom_group_keeps_working_and_its_sources` (app), existing group compile tests (contracts).

## 2. Storage folder validation (the 0700 error)
Cause: `validate_directory(root, caps.private_output)` required `open_existing_private_directory` (mode exactly 0700, owned by Core's
user) for the GSR backend's `output_root`, and `--clips-dir` at startup used the same check. That rule is right for Core's runtime
socket directory, the portal token store and the Recovery Store (nobody else may even list them) but wrong for a folder the user picked
inside their normal tree (`~/Videos/...` is 0755 by default).
Now (`private_fs::open_user_output_directory`): the folder must be a real directory (no symlink at the leaf), owned by Core's user, not
writable by "other", and group-writable only when the group is the user's own primary group. Readable-by-others (0755) is accepted: it
exposes clip contents, not integrity, and is the user's choice. Core never chmods/chowns/moves anything.
Unchanged and still strict (0700, owner only): the runtime/IPC directory (`ipc/socket.rs`), the token store, the Recovery Store, the GSR
runtime dir under /tmp. Atomic publication and the private staging inside the recovery store are unaffected (they never depended on the
clips folder being 0700; they use fd-relative operations and `renameat`).
Residual risk accepted: another local user who is in a group that owns a 0775 folder is rejected unless it is the user's own primary group;
a folder on a network or FAT mount may not honour modes at all (then the owner/other checks see what the kernel reports).
Settings error handling: a rejected folder stays in the field and stays pending, the reason appears under the field (path + cause, no
`Transient(...)`, no `(os error N)`), editing clears it, Done keeps the page open and the previous destination stays effective. The same
`plain_core_error` unwrap applies to every Core error shown in the UI. Typing a path now stages it on every edit (not only on Enter).
Tests: `a_normal_user_folder_is_accepted_but_unsafe_ones_are_rejected_and_never_modified` (spaces, Unicode, 0755/0750/0700/0775, 0777, 0702,
symlink, file, missing, root-owned /usr), `a_private_output_backend_accepts_a_normal_0755_folder...`, `debug_wrappers_never_reach_the_user`;
private-sway scenario N5 (rejected, editable, corrected, applied).

## 3. Player / Quick Editor surfaces
Outer panels use the Settings radius (16 px) with a 1 px border; the panel clips its children and `PanelCorners` paints the dimmed backdrop in
the four see-through corners (one clipped ring, no image, no readback). Padding 12 px, region gap 8 px, cards (gallery, markers, timeline dock)
radius 10 px, preview radius 8 px: libmpv still draws a plain rectangle UNDER the UI and the corners are covered by a ring in the panel colour,
so there is no mask in the video path, no extra pass, the aspect ratio is untouched. Player controls overlay and auto-hide, the simplified
toolbar and the collapsed markers/audio tracks are unchanged. Full screen is edge to edge (no radius, no margin).
Limitation: the preview corners are covered, not clipped; with a clip that exactly fills the preview (no letterbox bars) the 8 px corner ring is
what rounds it. Screenshots: 1920x1080 and 1280x720 in `~/.local/share/dev-artifacts/shadowless/rc4-physical-fixes/`.

## 4. Revised Alt+Z contract
Only the Quick Editor comes back after a normal hide. Dashboard, Library (Gallery) and Player reopen on the Dashboard (player resources
released as before); Settings reopens on the Dashboard when nothing is staged. Staged Settings (including a Done in progress or a Done that
failed and re-staged its changes) REFUSE the hide: Alt+Z, the toggle shortcut and the Hide button keep the overlay open and show "Apply or
discard your Settings changes before hiding the overlay." Core is asked to reopen at once (it had already flipped its flag); the surface never
goes away. Exempt, because they hide on purpose: the native folder dialog (page kept, restored afterwards) and the capture portal picker
(Core now announces `portal-select on` BEFORE closing the overlay so the app can tell the two apart). Escape contract, safe quit, dirty tracking,
job correlation and Recovery Store are untouched; the editor session (clip, trim, playhead, zoom, gains, output settings, unsaved changes) is
parked and restored paused exactly as in RC4.
Tests: private-sway scenarios N1 (player -> Dashboard), N3 (clean Settings -> Dashboard), N4 (dirty Settings refuses Alt+Z and Hide, Cancel then
allows it), H3/H4 (editor session kept), full regression A,B,C,E,F,G,S,T.
