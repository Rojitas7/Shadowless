# RC9 B7 independent re-review

**Hold B7 for RC9.** The migration and launcher fixes close several original paths. Cold startup can still strand Core
without its resident app, and a competing file writer can still lose newer settings. Close those two release gates
before accepting B7. L1 and W1 packaging remain outside this re-review.

Reviewed `5cabbf1` against its parent `dd1a844`, at worktree HEAD `3e28c15`. The merge `3d44089` has
`5cabbf1` as its second parent. Pre-fix results below are source comparisons. Where a test uses a new helper or signature,
the comparison applies its assertions to the equivalent pre-fix entry point.

## Per-fix verdict

Every test named below passed on the reviewed tree. “Fails before” describes the behavior the pre-fix source would produce.

| Fix | Original scenario after B7 | Named regressions and pre-fix evidence |
| --- | --- | --- |
| L2 | The launcher leaves occupied paths intact, validates base/ancestors and endpoint, and treats a failed live exchange as an error. Core alone removes refused, owner/type/mode-checked sockets under its directory lock. Cold readiness still has the race below. [Launcher](../../crates/core/src/launcher.rs#L200) · [Probe](../../crates/core/src/launcher.rs#L265) · [Core bind](../../crates/core/src/ipc/socket.rs#L10) | `launcher_leaves_occupied_socket_paths_untouched` fails before because cold start unlinks the regular file. `launcher_rejects_insecure_runtime_base_before_startup` fails before because quit skips validation. `launcher_probe_deadline_expires_during_partial_reply` would hang on an open non-terminating reply with the old reader. Its injected reader checks the loop budget and leaves real I/O untested. |
| L5 | Fixed for new toggles on normal paths. Dev has a separate XDG filename, Hyprland marker and HKCU Run value. Launch, Settings and the production migration entry point share the absolute XDG resolver. Existing dev pollution needs separate treatment. [Linux names](../../crates/core/src/autostart.rs#L17) · [Markers](../../crates/core/src/autostart.rs#L163) · [Run key](../../crates/core/src/autostart.rs#L362) · [XDG](../../crates/core/src/paths.rs#L79) · [Migration](../../crates/core/src/legacy_migration.rs#L675) | `dev_autostart_preserves_the_production_hyprland_block` fails before because dev rewrites the production block. `windows_run_value_matches_the_desktop_launcher_command` has a red dev-name assertion against the old shared value. The quoted command already matched. `xdg_variables_win_and_relative_or_empty_values_are_ignored` already passes before and tests the resolver in isolation. |
| S1 | Competing current Cores, including ones on distinct sockets or pipes, and the migration API serialize on one canonical profile-directory lock. Ordinary app and CLI controls submit IPC. External file writers and direct `Settings::save` bypass this lock. See the write races below. [Unix start](../../crates/core/src/serve_unix.rs#L59) · [Unix lifetime](../../crates/core/src/ipc/unix.rs#L65) · [Windows lifetime](../../crates/core/src/ipc/windows.rs#L106) · [Lock](../../crates/core/src/settings/profile.rs#L14) | `settings_profile_rejects_a_second_writer_until_drop` fails before at the equivalent two-Core admission check. `settings_stage_preserves_an_intervening_edit` fails before because rename replaces the edit. `settings_writer_rejects_hard_linked_destination` fails before because save succeeds by replacing the destination link while the original link's bytes survive. |
| S2 | The reported migration paths are closed for stable inputs. Dev rejects explicit migration. Production overrides suppress discovery. The explicit-source alias check runs before attaching settings to Core. Migration checks open-file identities. An override alone can still attach Core to a legacy file. [Discovery](../../crates/core/src/serve_unix.rs#L164) · [Startup guard](../../crates/core/src/serve_unix.rs#L59) · [Identity guard](../../crates/core/src/legacy_migration.rs#L553) | `migration_rejects_the_source_aliased_through_a_directory` fails before because the merge renames over the source. `overridden_settings_never_implicitly_discover_the_legacy_source` fails before because serve fills in the discovered legacy source even with a destination override. Dev also accepted the explicit source. |
| S3 | The reported malformed INI, malformed destination and empty/directory marker are rejected by migration. A zero-byte source is still accepted as empty, and a file truncated on a valid record boundary can still parse. A normal setting change after a failed import can overwrite the damaged destination. [INI](../../crates/core/src/legacy_migration.rs#L55) · [Strict settings](../../crates/core/src/settings.rs#L443) · [Marker](../../crates/core/src/legacy_migration.rs#L619) · [Core load](../../crates/core/src/ipc/core.rs#L354) | All fail before. `damaged_ini_does_not_write_settings_or_completion` gets a success marker from the permissive parser. `damaged_core_settings_are_preserved` permits a filtered rewrite. `an_empty_migration_marker_does_not_count_as_completion` returns AlreadyDone. |
| S4 | Existing usable Linux roots are canonicalized and checked. A usable stored root can rescue an unusable default. A simple missing absolute path survives on disk, but Core only selects it if usable at startup. More complex disconnected paths can still be lost from the plan. [Resolution](../../crates/core/src/paths.rs#L215) · [Plan](../../crates/core/src/legacy_migration.rs#L371) · [Default](../../crates/core/src/serve_unix.rs#L320) · [Active root](../../crates/core/src/ipc/capture.rs#L527) | All fail before. `migration_preserves_clips_through_a_symlinked_leaf` stores the symlink path. `migration_retains_a_disconnected_custom_clips_folder` leaves the choice unset. `usable_stored_clips_are_available_when_the_default_is_unusable` hits default-folder setup before reading the stored path. The tests cover persistence and selection helpers. |
| W2 | The native serve path tries Shadowless primary/backup, then Captail primary/backup. Syntax and mapped scalar type errors advance to backup. Candidate validation still admits some files that legacy Windows rejects. [Order](../../crates/core/src/paths.rs#L135) · [Call](../../crates/core/src/ipc/windows.rs#L131) · [Selection](../../crates/core/src/legacy_migration.rs#L530) · [Types](../../crates/core/src/legacy_migration_windows.rs#L31) | Both fail before. `damaged_windows_primary_uses_the_intact_backup` stops at the first existing file. `windows_json_rejects_incompatible_property_types` accepts or ignores the bad fields. These are Linux-hosted JSON fixtures. |
| L6 | Generated XDG entries use exact template recognition. Hyprland updates preserve surrounding text and Linux rolls back Hyprland then XDG when settings commit fails. The check-to-write window remains and Windows still updates Run before saving. [Recognition](../../crates/core/src/launcher.rs#L500) · [Linux rollback](../../crates/core/src/autostart.rs#L276) · [Windows ordering](../../crates/core/src/ipc/core.rs#L499) | All fail before on the relevant assertions. `the_desktop_identity_matches_0_3_and_never_replaces_a_users_entry` loses the extra key with the legacy comment. `launch_at_login_follows_a_moved_appimage_but_is_never_turned_on` rewrites the hidden entry's Exec. `disable_missing_entry_is_ok_and_user_entries_are_preserved` allows removal of the custom entry. `hyprland_edits_are_checked_against_the_planned_contents` permits a stale plan. `autostart_restores_both_files_when_settings_commit_fails` leaves both files changed. |

## Findings

1. **Blocker · L2. Cold startup can abandon a healthy Core.** Core publishes the socket at bind, then chmods it
   to `0600`, builds Core and begins serving. A launcher probing between bind and chmod rejects the mode. A
   launcher probing after chmod can connect while the Core loop is still doing startup work. One 500 ms request
   timeout exits the 10 s startup loop via `?`, before app spawn. A second launcher cannot spawn while the launch
   lock is held. Once Core answers it forwards without spawning the resident app, so it cannot recover the first
   launch. Core's directory lock still prevents two ordinary Cores. Legacy probing also collapses a full-queue
   `EAGAIN` into “no legacy,” so it can start alongside a busy 0.3. Core's own stale check uses blocking connect.
   [Bind and mode](../../crates/core/src/ipc/socket.rs#L37) · [Core startup](../../crates/core/src/ipc/unix.rs#L74) · [Cold wait](../../crates/core/src/launcher.rs#L390) · [Legacy probe](../../crates/core/src/launcher.rs#L376)
2. **Blocker · S1/S2/S3/L6. Newer files can still be overwritten.** Settings commit and record publishing verify
   then use a replacing rename. An independent writer can create a previously absent destination/marker or replace
   an existing destination after the last check. Existing desktop updates and deletes have the same gap.
   Separately, Core stages from cached settings and snapshots the disk only at staging time. A valid external edit
   made since load but before staging is accepted as the baseline and lost on the next IPC toggle. After a strict
   migration failure the same path can discard the damaged file through Core's tolerant load/save. Passing a
   known 0.3 path as the settings override alone (Linux `--settings-file` or Windows `SHADOWLESS_SETTINGS`)
   suppresses discovery and lets a later IPC setting change replace that file. A rename-safe insert is already
   used for new desktop files. An existing-file replacement needs a shared writer contract
   and a baseline that corresponds to the data being merged. Stat checks alone leave a window for writers
   outside that contract. [Stage and commit](../../crates/core/src/settings.rs#L472) · [Record publish](../../crates/core/src/legacy_migration.rs#L634) · [Desktop writes](../../crates/core/src/launcher.rs#L567) · [IPC persistence](../../crates/core/src/ipc/capture.rs#L289) · [Windows override](../../crates/core/src/ipc/windows.rs#L131)
3. **Medium · L6. Rollback covers ordinary Linux errors only.** Linux applies XDG, then Hyprland, then settings,
   and restores in reverse order. A kill between steps leaves partial state through restart. Rollback checks bytes
   against its output, so an editor's replacement with identical bytes can be mistaken for the file it installed.
   A conflicting edit is reported and retained, but there is no startup reconciliation. On Windows a failed
   settings save leaves the Run value updated or deleted. A customized Run command gets no ownership check.
   [Linux apply and restore](../../crates/core/src/autostart.rs#L241) · [Windows Run](../../crates/core/src/autostart.rs#L370) · [Windows settings](../../crates/core/src/ipc/core.rs#L508)
4. **Medium · S4. Reconnecting can leave the library on the default.** Reconnecting a missing folder while
   Core is alive leaves the default active until reselection or restart. A disconnected custom symlink is
   stored unresolved. With a usable default, a later restart still rejects that leaf after it reconnects.
   Existing custom folders can also become unavailable between migration's first validation and planning's
   second resolution. [Planning](../../crates/core/src/legacy_migration.rs#L371) · [Validation](../../crates/core/src/legacy_migration.rs#L574) · [Core output](../../crates/core/src/ipc/capture.rs#L527) · [Leaf check](../../crates/core/src/ipc/capture.rs#L687)
5. **Medium · W2. An accepted primary can still mask a valid backup.** A primary containing
   `{"CaptureOverlays":[42]}` passes the outer array check. Legacy deserializes `List<CaptureOverlay>` and
   falls back on this type error. An invalid unmapped property such as string `ReplayEnabled` also passes.
   The accepted primary can generate a zero-import completion marker. [Rust types](../../crates/core/src/legacy_migration_windows.rs#L31) · [Legacy schema](../../src/Shadowless/Config.cs#L29) · [Legacy fallback](../../src/Shadowless/Config.cs#L103)
6. **Low · S1. Lock and stamp edge cases.** The persistent lock file is harmless after a local crash. The
   handle owns the OS lock. Local btrfs has ordinary file-lock semantics, and a separate snapshot has separate
   files. On Unix, unlinking the lock or replacing the profile directory while Core is running can create a new
   lock inode, allowing a second writer while the first still writes by path. NFS depends on server/client
   locking and mount options such as client-local locking. Native NFS and Windows/SMB behavior is unverified.
   Windows allows read/write sharing on the lock handle and denies delete sharing while it is held. Snapshot
   handles use the Rust defaults, including delete sharing, so they do not reserve the destination pathname.
   Unix ctime and cross-platform mtime are compared on both lock acquisition and snapshot verification. A
   backup tool restoring timestamps or changing mode can cause a false “changed” with identical bytes.
   Default Linux and Windows first run create the parent. Explicit paths and the public migration helper require
   an existing parent. Missing explicit parents fail early rather than on first save.
   [Lock and stamps](../../crates/core/src/settings/profile.rs#L14) · [Linux first run](../../crates/core/src/serve_unix.rs#L548) · [Windows first run](../../crates/core/src/ipc/windows.rs#L85)
7. **Low · L5/L6. Legacy bytes and already polluted installs.** Production XDG output matches 0.3's order,
   filenames, escaping, arguments and LF terminators. Hyprland markers and both instruction encodings match
   for valid UTF-8 launcher paths. B7 replaces blocks in place and 0.3 appended replacements. The 0.3 Hyprland
   editor processed raw bytes. B7 rejects the whole file if even an unrelated comment contains invalid UTF-8.
   A pre-fix dev instruction already under the production marker also remains there. Dev targets its new
   marker, and production refuses the old dev instruction as user-edited. The Windows names are `Shadowless`
   and `ShadowlessDev`. A pre-fix dev value in the old `Shadowless` slot remains untouched by dev.
   [0.3 desktop_entry.cpp](/home/zefth/.local/share/dev-artifacts/shadowless/legacy-linux-023bb25/linux/app/desktop_entry.cpp:14) · [Hyprland codec](../../crates/core/src/autostart.rs#L136) · [XDG generation](../../crates/core/src/launcher.rs#L450) · [Bounded UTF-8 read](../../crates/core/src/launcher.rs#L555)

Migration opens the legacy candidates read-only. Stable source aliases are refused before replacement, and
parse, clip, staging and marker failures leave the legacy bytes intact. Settings can already be committed if the
marker fails, the deferred S5 gap. The guarantees depend on stable paths and cooperative profile writers. The
current check-to-rename window precludes an unconditional guarantee against concurrent path swaps.
[Migration order](../../crates/core/src/legacy_migration.rs#L516)

## Ranked fixes and test shape

1. Keep the launch ownership lock and retry readiness within one startup deadline when a just-spawned Core
   is not ready. Publish the socket safely and preserve fail-closed behavior for occupied or unknown endpoints.
   Pause between bind and chmod and delay the first valid reply beyond 500 ms. Start two launchers and require
   one Core and one resident app. Cover a permanently partial reply and a full legacy accept queue.
2. Use atomic no-clobber publication when creating settings or the marker. Tie Core writes to the loaded baseline
   and use the same lock for all supported writers. Reject overrides aliased to known legacy files. Preserve
   damaged settings through startup and a subsequent
   IPC write. Inject edits before staging and between verification and publication. Assert newer bytes and every
   legacy candidate survive, including when marker creation fails after settings publication.
3. Reconcile partial login changes and give Windows a reversible settings commit path. Test failures at each
   write boundary, interruption and restart, a concurrent edit during rollback, and separate native Run names.
   Use literal 0.3 XDG, Lua and hyprlang fixtures with apostrophes, Unicode, backslashes and escaped Exec fields.
4. Cover a dangling custom symlink, reconnect in the same Core session, and an unusable default.
   Try a valid Windows backup behind both a malformed nested array and a mistyped unmapped legacy property.
5. Check the lock with two processes, kill/reacquire, an absent parent, metadata-only changes, and native
   Windows rename/share behavior. Exercise NFS with the supported locking configuration if profiles are shared.

**Ponytail.** Route the unused-in-tree public migration wrapper through the locked profile method and share its
outcome reporting and XDG resolution. Reuse a staged publication primitive for settings, marker and desktop
writes, with explicit insert and replacement behavior. Share Exec escaping across profiles. Resolve the legacy
clips root once per plan. Keep bounded reads, exclusive staging, file identity and link checks, and rollback checks.

## Verification

Ran `cargo +stable test -p shadowless-client -p shadowless-core-proto -p shadowless-media` offline. The isolated
rerun used `--no-fail-fast` and scratch XDG/cache/temp paths. **348 passed, 8 Core fixtures were blocked**. Four
hit Unix bind `EPERM` and four launcher fixtures rejected the sandbox's `/tmp` ancestor (UID 65534). The initial
run also hit two read-only cache failures that cleared with the scratch XDG cache. Opus reports **356 passing
natively**. The sandbox's ancestor check also preempts the end-to-end portion of the occupied-file test.
Windows, NFS, btrfs and real desktop login were reviewed from source. PowerShell was unavailable,
so the distribution context was checked with Git and direct reads.

## Follow-up fix status

| Item | Status | Regression coverage |
| --- | --- | --- |
| W2 · Finding 5 | Windows migration checks all 44 legacy config properties and the types of both list elements before choosing a source. It handles nullable reference values and mistyped repeated properties. **Opus correction:** names match case-sensitively, as 0.3 reads them (default System.Text.Json options; differently cased keys are ignored, not imported or rejected). | Malformed overlay elements and mistyped unmapped properties use the intact backup. A valid primary wins. |
| Windows settings override alias | Windows checks its known roaming legacy candidates with the same profile guard as Linux. Only a confirmed file identity match rejects an otherwise valid override. | Linux-hosted tests refuse overrides naming the primary or backup and accept an independent settings file when a candidate cannot be read. |
| L6 · Finding 3 | Windows saves settings before writing or removing the Run value. Native registry verification remains pending. Linux startup reconciliation after interrupted XDG, Hyprland and settings writes remains open. Windows settings can be saved if the subsequent registry update fails. | An injected settings save failure leaves Run untouched. The success path verifies that settings are saved before Run is updated. |
| S4 · Finding 4 | Migration retains a dangling custom symlink as the stored choice. Idle Core retries the saved root at capture start and library refresh and uses the validated target after reconnect. | The regression migrates a dangling link, checks the fallback and reconnection through IPC and capture start in the same Core, and verifies that the stored path stays intact. The existing unusable-default fixture checks startup with a usable saved root. |

The five-crate workspace run passed **410 tests** with **10 blocked by the sandbox**. The
previous native baseline was 413 passing tests. The app run with `--features mpv` passed
**102 tests**, with **2 blocked by D-Bus socket binding** and **1 ignored**
(`legacy_library_names_all_resolve`). The offline Core check for
`x86_64-pc-windows-msvc` passed. Each follow-up regression was observed failing before
its fix and passing afterward.

Sandbox-blocked fixtures:

- Launcher runtime ancestor ownership check on `/tmp`
  - `a_held_launch_lock_refuses_a_second_start`
  - `a_start_launches_core_then_the_app_and_shows_the_dashboard`
  - `cold_start_waits_for_a_core_that_is_still_starting`
  - `commands_that_need_a_running_instance_do_not_start_one`
  - `development_launches_never_touch_the_production_identity`
- Unix socket bind
  - `a_busy_0_3_with_a_full_accept_queue_is_still_detected`
  - `a_running_0_3_instance_is_never_taken_over`
  - `a_running_core_receives_each_command_and_background_is_a_no_op`
  - `the_pre_rename_build_is_detected_too`
  - `talks_to_a_fake_discord`
- App tray tests that launch a private D-Bus session
  - `dropping_the_tray_releases_its_bus_name_immediately_on_a_quiet_bus`
  - `the_item_registers_with_a_host_that_was_already_there_and_with_one_that_appears_later`
