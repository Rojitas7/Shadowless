# RC9 production upgrade review

Reviewed `d234648` on `duo/rc9prod-codex`, equal to `dev/0.4.0-unified` at review time.
Traced `1340e56`, `2e67588` and `abd3139` into HEAD, with `c4461ec` and `2bb8500` as historical context.
Compared the launch, storage and login contracts with the production-path and AppImage docs, the migration and
threat-model docs, and the checked-in Qt and Windows 0.3 code.

## Linux launcher, identity and login

- **L1 · Blocker — The checked-in AppImage cannot start the release launcher.** AppRun execs
  `usr/bin/shadowless-core`, while the builder stages `usr/bin/shadowless` and the Qt overlay, then checks
  the Qt binary's version. Even an extracted-package `--help` fails through AppRun. Stage the production Core
  and resident app together and test the actual staged AppRun, including a temporary profile upgrade.
  [AppRun:40](../../linux/packaging/AppRun#L40) · [build_appimage.py:59](../../linux/packaging/build_appimage.py#L59) · [build_appimage.py:158](../../linux/packaging/build_appimage.py#L158)
- **L2 · Blocker — Launcher stale cleanup bypasses Core's socket safeguards.** A regular file at
  `core.sock` is deleted after the failed probe. A failed probe of a live server can also be mistaken for
  a stale endpoint. The launcher connects before checking the runtime directory, socket type or owner,
  and the probe has no read deadline, so a wedged server can hang even the advertised 10-second startup
  wait. An unsafe runtime ancestor also defeats the private leaf's pathname stability. Validate the runtime
  base and endpoint before use, bound IPC, and leave stale removal to Core's locked, owner/type-checked bind.
  [launcher.rs:197](../../crates/core/src/launcher.rs#L197) · [launcher.rs:252](../../crates/core/src/launcher.rs#L252) · [launcher.rs:271](../../crates/core/src/launcher.rs#L271) · [core.rs:53](../../crates/core/src/ipc/core.rs#L53) · [socket.rs:10](../../crates/core/src/ipc/socket.rs#L10)
- **L3 · Medium — The legacy-instance guard has a startup race and is one-way.** Qt takes
  `shadowless-linux.lock` before binding its socket. A concurrent 0.4 launch can miss that window and start
  another recorder. Starting the old binary after 0.4 also bypasses the guard because Qt only checks old
  endpoints. Hold a 0.3-compatible interlock for the production Core lifetime and account for the pre-rename
  variant. Recheck under the interlock and surface the existing quit guidance when startup is blocked.
  [main.cpp:23](../../linux/app/main.cpp#L23) · [main.cpp:47](../../linux/app/main.cpp#L47) · [launcher.rs:209](../../crates/core/src/launcher.rs#L209) · [launcher.rs:271](../../crates/core/src/launcher.rs#L271)
- **L4 · Medium — Partial startup can leave Core running without a UI.** The detached spawn drops the child
  handle. If the app is missing or exits, subsequent invocations see a live Core and only forward commands.
  Killing the launcher after Core startup or timing out while Core is still initializing produces the same
  gap. Track child readiness and ownership, and let the next launcher recover the resident app without
  starting another recorder or interrupting capture.
  [launcher.rs:154](../../crates/core/src/launcher.rs#L154) · [launcher.rs:197](../../crates/core/src/launcher.rs#L197) · [launcher.rs:285](../../crates/core/src/launcher.rs#L285)
- **L5 · Blocker — Development autostart can overwrite production login state.** On Hyprland, dev and
  production use the same config and block markers. Enabling dev replaces the old production command with
  the dev launcher, and disabling dev removes the block. On Windows, both builds write or delete the same
  HKCU `Run\Shadowless` value. Give dev its own markers and registry value, or disable its login integration
  by default. Use one absolute XDG base resolver for launch, migration and Settings so relative or empty
  variables cannot send them to different directories.
  [autostart.rs:70](../../crates/core/src/autostart.rs#L70) · [autostart.rs:100](../../crates/core/src/autostart.rs#L100) · [autostart.rs:216](../../crates/core/src/autostart.rs#L216) · [autostart.rs:299](../../crates/core/src/autostart.rs#L299)
- **L6 · Medium — User-managed desktop files and config edits can be overwritten.** A hidden identity
  entry that retains the 0.3 comment is regenerated wholesale, losing user-added keys. Automatic login
  repair uses a name/command heuristic and global string replacement. The Settings toggle replaces or
  deletes the entire login entry and rewrites a previously read Hyprland file, which can discard concurrent
  edits. Disable can change Hyprland before XDG removal fails, and Core applies the external changes before
  committing Settings. Update only verified generated fields or blocks, detect intervening edits, and
  reconcile partially completed changes on retry.
  [launcher.rs:347](../../crates/core/src/launcher.rs#L347) · [launcher.rs:380](../../crates/core/src/launcher.rs#L380) · [autostart.rs:165](../../crates/core/src/autostart.rs#L165) · [autostart.rs:216](../../crates/core/src/autostart.rs#L216) · [core.rs:499](../../crates/core/src/ipc/core.rs#L499)
- **L7 · Medium — Desktop/config staging and logs follow unverified paths.** A symlinked autostart or
  applications directory redirects the rename into its target tree. A pre-existing linked temporary
  file or log can redirect a write to an unrelated file. Desktop entry reads are also unbounded and can
  block on a special file. Use exclusive regular-file staging, bounded reads and validated, stable parent
  directories. Preserve intended dotfile symlinks explicitly and check the target before editing.
  [launcher.rs:309](../../crates/core/src/launcher.rs#L309) · [launcher.rs:318](../../crates/core/src/launcher.rs#L318) · [launcher.rs:351](../../crates/core/src/launcher.rs#L351) · [launcher.rs:397](../../crates/core/src/launcher.rs#L397) · [autostart.rs:183](../../crates/core/src/autostart.rs#L183)
- **L8 · Medium — Login repair is incomplete after moving an AppImage.** Automatic repair touches
  only the XDG entry, so Hyprland can keep running the missing path. It skips escaped paths, while
  automatic desktop writes can emit broken entries for a non-UTF-8 filename or a filename with line
  breaks. Migration treats any existing login file as enabled, including `Hidden=true`. Repair verified
  entries on both desktop paths, validate filenames before writing, and read effective login state.
  [launcher.rs:326](../../crates/core/src/launcher.rs#L326) · [launcher.rs:380](../../crates/core/src/launcher.rs#L380) · [autostart.rs:23](../../crates/core/src/autostart.rs#L23) · [lib.rs:39](../../crates/core/src/lib.rs#L39)
- **L9 · Low — Cold CLI parity and errors.** Qt supports `--version` and `-v`, which now fail.
  A cold `--capture` sends a toggle after startup. With migrated replay-on-launch enabled, that can stop
  the replay Core just started. Initial command errors are discarded and refusals go only to stderr,
  which is often invisible on a desktop launch. Restore version handling, define cold capture
  semantics, and surface failures through the launch entry point.
  [main.cpp:17](../../linux/app/main.cpp#L17) · [launcher.rs:225](../../crates/core/src/launcher.rs#L225) · [launcher.rs:407](../../crates/core/src/launcher.rs#L407) · [core.rs:544](../../crates/core/src/ipc/core.rs#L544)

## S3 Linux and shared migration transaction

- **S1 · Blocker — Settings and marker updates lack a profile-wide lock.** Linux runs migration before
  acquiring the runtime-directory lock. A second production `serve` can migrate while the first process
  starts or writes Settings, even if the second later loses the socket lock. Windows reserves the selected
  pipe first, but distinct pipes can still share the same settings. The shared read/merge/replace can lose
  another process's edits. Hold a single-writer lock scoped to the settings profile through migration and
  Core ownership, and validate the two file identities before writing.
  [serve_unix.rs:49](../../crates/core/src/serve_unix.rs#L49) · [ipc/unix.rs:47](../../crates/core/src/ipc/unix.rs#L47) · [ipc/windows.rs:106](../../crates/core/src/ipc/windows.rs#L106) · [legacy_migration.rs:464](../../crates/core/src/legacy_migration.rs#L464)
- **S2 · Blocker — The Linux explicit path can overwrite the legacy source.** The serve parser accepts
  `--legacy-config` in a dev build and allows `--settings-file` to name the same file, including an alias
  through a symlinked directory. In that case the save can replace the original INI with Core settings.
  Conversely, a production serve with an overridden settings destination still implicitly discovers real
  legacy data. Ordinary defaults are disjoint. Restrict automatic migration to the intended production
  launch and canonical destination, and reject source/destination aliases before staging.
  [serve_unix.rs:58](../../crates/core/src/serve_unix.rs#L58) · [serve_unix.rs:192](../../crates/core/src/serve_unix.rs#L192) · [serve_unix.rs:210](../../crates/core/src/serve_unix.rs#L210) · [legacy_migration.rs:487](../../crates/core/src/legacy_migration.rs#L487)
- **S3 · Medium — Damaged data can be marked complete or overwritten.** A truncated INI with no usable
  keys, or a malformed line that the parser silently drops, can still produce a success marker. Existing
  UTF-8 Core settings are parsed tolerantly on a second read, so a partially corrupt file can get
  replaced with the subset that parsed plus legacy choices. Any existing marker path suppresses import,
  even a directory or an empty file. Parse once, distinguish damaged data from an intentionally empty
  config, and require a valid regular versioned completion record.
  [legacy_migration.rs:54](../../crates/core/src/legacy_migration.rs#L54) · [legacy_migration.rs:464](../../crates/core/src/legacy_migration.rs#L464) · [settings.rs:430](../../crates/core/src/settings.rs#L430)
- **S4 · Medium — Clips can disappear from the active library.** Migration accepts an existing absolute
  path with parent components or a symlinked leaf. Core later rejects symlinked leaves and other unusable
  roots and can silently use the default, after the migration reports success. If the *default* folder is
  itself a symlink or unavailable, the production CLI can fail before it reads a usable custom legacy
  folder. Missing or disconnected custom folders are skipped permanently in the one-time plan. Validate
  with the effective backend rules, retain temporarily unavailable choices, and resolve the migrated
  folder before requiring a usable default.
  [legacy_migration.rs:329](../../crates/core/src/legacy_migration.rs#L329) · [serve_unix.rs:219](../../crates/core/src/serve_unix.rs#L219) · [capture.rs:545](../../crates/core/src/ipc/capture.rs#L545) · [capture.rs:687](../../crates/core/src/ipc/capture.rs#L687)
- **S5 · Medium — Crash recovery covers process interruption with stable input, with gaps in durability
  and reporting.** Settings and marker are synced and renamed separately. Parent-directory durability
  is unchecked. If the marker write fails after settings commit, the next run keeps the applied values
  but reconstructs a different record, and the UI incorrectly says nothing carried over. After an
  interruption and downgrade, a rerun can combine values applied before the crash with newer legacy
  deferred values. Keep a stable transaction snapshot or journal, explicitly report a partial commit,
  and sync directory updates where supported before treating migration as durable.
  [legacy_migration.rs:480](../../crates/core/src/legacy_migration.rs#L480) · [legacy_migration.rs:509](../../crates/core/src/legacy_migration.rs#L509) · [settings.rs:445](../../crates/core/src/settings.rs#L445) · [system_page.rs:185](../../apps/shadowless-app/src/system_page.rs#L185)
- **S6 · Low — Legacy read checks do not cover all path and encoding failures.** Auto-discovery skips
  a final symlink or a metadata error, while ancestor symlinks are followed and the open can race the
  file-type check. Explicitly pointing to a FIFO can block before the regular-file check. The 1 MiB
  cap and UTF-8 check protect ordinary files, but a non-UTF-8 legacy file fails and a non-UTF-8 default
  folder can be converted lossily during planning. Use safe regular-file opens and preserve path bytes
  or diagnose unsupported encodings and candidates explicitly.
  [paths.rs:68](../../crates/core/src/paths.rs#L68) · [legacy_migration.rs:31](../../crates/core/src/legacy_migration.rs#L31) · [legacy_migration.rs:329](../../crates/core/src/legacy_migration.rs#L329)

## Windows desktop migration

- **W1 · Blocker — No production Windows entry point is wired or verified.** The desktop release
  workflow still publishes the WPF app. The unified CI kit stages a dev Core, whose candidate
  list is empty, and the standalone Rust app defaults to the dev pipe and rejects the legacy
  `--background` argument. The checked-in desktop release path therefore never reaches this
  production migration. Build and stage the production binaries behind the stable desktop launcher,
  and exercise first launch and login on Windows. I found no definite Windows-only compile error in
  the reviewed migration source by inspection. Both the build and the entry point remain unverified.
  [release.yml:151](../../.github/workflows/release.yml#L151) · [BuildRelease.ps1:37](../../tools/BuildRelease.ps1#L37) · [unified-ci.yml:239](../../.github/workflows/unified-ci.yml#L239) · [launch.rs:40](../../apps/shadowless-app/src/launch.rs#L40) · [launch.rs:83](../../apps/shadowless-app/src/launch.rs#L83)
- **W2 · Medium — An intact backup is ignored when the primary exists but is damaged.** 0.3 tries
  `config.json.bak` after a failed read and copies the older Captail backup when available. 0.4 chooses
  by file existence before parsing, so a corrupt primary can fail every launch despite a usable backup.
  JSON scalar fields are also stringified across types, so a numeric boolean or structured value can
  be treated as a setting or silently dropped. Try candidates in order until a valid file is read,
  type-check each field, and keep the successful source and skipped reasons in the record.
  [Config.cs:103](../../src/Shadowless/Config.cs#L103) · [AppDataPaths.cs:31](../../src/Shadowless/Distribution/AppDataPaths.cs#L31) · [paths.rs:68](../../crates/core/src/paths.rs#L68) · [paths.rs:135](../../crates/core/src/paths.rs#L135) · [legacy_migration_windows.rs:23](../../crates/core/src/legacy_migration_windows.rs#L23)
- **W3 · Medium — Windows folder and settings failures can be silent.** An omitted output path
  under redirected Videos falls back to `%USERPROFILE%\Videos`, whereas 0.3 asks the Windows Videos
  known folder. A valid explicit path avoids that fallback, subject to the checks in S4. If either
  app-data variable is unavailable, or the settings directory cannot be created, the Windows resolver
  returns no settings path and there is no migration failure notice. Use Windows known folders for
  defaults and report unavailable settings paths without losing the legacy source.
  [Config.cs:83](../../src/Shadowless/Config.cs#L83) · [paths.rs:123](../../crates/core/src/paths.rs#L123) · [legacy_migration.rs:447](../../crates/core/src/legacy_migration.rs#L447) · [ipc/windows.rs:85](../../crates/core/src/ipc/windows.rs#L85)
- **W4 · Medium — Some translated settings do not carry over as advertised.** Windows initializes
  Discord presence before loading settings, leaving migrated presence disabled until a live change.
  A valid custom hex accent is skipped by the shared preset-only validator and its value is omitted
  from the record. Windows migration leaves the Run value untouched, but the app's persisted login
  indication defaults to off even if the legacy value still launches the app. Load settings before
  presence initialization, defer unsupported accents with their original values, and detect existing
  login state without rewriting the user's command on startup.
  [ipc/windows.rs:118](../../crates/core/src/ipc/windows.rs#L118) · [core.rs:345](../../crates/core/src/ipc/core.rs#L345) · [Config.cs:372](../../src/Shadowless/Config.cs#L372) · [settings.rs:88](../../crates/core/src/settings.rs#L88) · [settings.rs:389](../../crates/core/src/settings.rs#L389)
- **W5 · Low — Linux INI fixtures are included in Windows tests with Unix path assumptions.**
  The fixture substitutes a native Windows path without escaping backslashes. The INI decoder consumes
  those escapes, so the shared test expecting that path to be imported will fail on Windows. Escape
  paths in the fixture or gate Qt-only tests, and run native JSON fixtures with production startup,
  Unicode paths, a backup file and a redirected folder.
  [legacy_migration_tests.rs:6](../../crates/core/src/legacy_migration_tests.rs#L6) · [legacy_migration_tests.rs:47](../../crates/core/src/legacy_migration_tests.rs#L47) · [legacy_migration.rs:74](../../crates/core/src/legacy_migration.rs#L74)

## Checked and sound

- With a listening 0.3 socket, the launcher has the right current and pre-rename names, refuses ordinary
  takeover and uses Qt's newline-delimited quit command for explicit quit. Verb precedence matches 0.3.
  Core itself locks the private owner-checked directory, binds owner-only sockets and removes stale
  sockets only after type, mode, owner and connect checks.
- Default profile selection is compile-time. Linux settings, state, cache and runtime defaults are
  distinct by profile. The production app and Core use the same socket in the launcher's arguments.
  Standard Windows desktop source paths match 0.3's roaming app data, with separate local state/cache
  subdirectories. Store LocalState and StartupTask remain separate packaging work.
- On the ordinary production paths, the original INI/JSON is read-only. Migration sets a folder
  preference without moving clips and leaves supported explicit 0.4 values in place. Existing clips
  directories are left at their existing permissions. The shared writer stages and syncs file
  contents before atomic replacement. The marker is written after settings read-back on a changed
  merge. A process kill and rerun with stable input converges for the settings. A completed
  downgrade/re-upgrade with its 0.4 profile intact leaves 0.4 choices intact and skips import even
  when the old config changed. The normal Windows JSON reader handles UTF-8 and a UTF-8 BOM.
  Successful runs are silent in the UI. Explicit failure states reach the UI if the app connects.
- Offline stable Linux library tests filtered on `launcher legacy_migration paths autostart` ran with
  temporary home, XDG and Cargo directories. **34 passed and 5 could not bind their fixture sockets**
  at `launcher_tests.rs:40` or `:59` with `EPERM`. A separate temporary AF_UNIX bind returned the same
  error. The AppRun stub and all Linux and Windows-JSON migration fixtures passed on Linux. Windows
  was reviewed statically. No real profile, installed build or clips were used. PowerShell was absent,
  so the project context script was replaced by read-only Git and source checks.

## RC9 verdicts

- **Linux launcher — Not releasable for RC9.** Resolve L1, L2 and L5 and verify the real staged launcher and legacy coexistence.
- **S3 Linux — Not releasable for RC9.** Resolve S1 and S2 and verify custom clips-folder continuity and interrupted migration.
- **Windows desktop — Not releasable for RC9.** Resolve W1 and the shared single-writer issue, then compile and verify the production upgrade path on Windows.

## Fix status

| Finding | Status | Regression coverage or remaining work |
| --- | --- | --- |
| L1 | Deferred | Production AppImage staging remains an owner packaging decision. |
| L2 | Fixed | `launcher_leaves_occupied_socket_paths_untouched`, `launcher_rejects_insecure_runtime_base_before_startup`, `launcher_probe_deadline_expires_during_partial_reply`. Core retains ownership of stale endpoint removal. Live listener tests require a host that permits Unix socket binds. |
| L3 | Deferred | The compatible 0.3 lifetime interlock and pre-rename variant need an isolated coexistence test. |
| L4 | Deferred | Resident-app readiness and recovery need a separate lifecycle change. |
| L5 | Fixed | `dev_autostart_preserves_the_production_hyprland_block`, `windows_run_value_matches_the_desktop_launcher_command`, `xdg_variables_win_and_relative_or_empty_values_are_ignored`. Windows checks use pure helpers and a cross-build. |
| L6 | Fixed | `the_desktop_identity_matches_0_3_and_never_replaces_a_users_entry`, `launch_at_login_follows_a_moved_appimage_but_is_never_turned_on`, `disable_missing_entry_is_ok_and_user_entries_are_preserved`, `hyprland_edits_are_checked_against_the_planned_contents`, `autostart_restores_both_files_when_settings_commit_fails`. |
| L7 | Deferred | Desktop file reads and staging are bounded and exclusive. Directory ancestry and launcher log paths still need validation. |
| L8 | Deferred | XDG repair handles generated entries with escaped paths. Hyprland repair after moving an AppImage and effective login-state detection remain open. |
| L9 | Deferred | Cold CLI parity and capture behavior remain open. |
| S1 | Fixed | `settings_writer_rejects_hard_linked_destination`, `settings_stage_preserves_an_intervening_edit`, `settings_profile_rejects_a_second_writer_until_drop`. Windows Core cross-compiles with the same profile lock. Native Windows locking is unverified. |
| S2 | Fixed | `migration_rejects_the_source_aliased_through_a_directory`, `overridden_settings_never_implicitly_discover_the_legacy_source`. |
| S3 | Fixed | `damaged_ini_does_not_write_settings_or_completion`, `damaged_core_settings_are_preserved`, `an_empty_migration_marker_does_not_count_as_completion`. Damaged completion records produce a failure and remain in place. |
| S4 | Fixed for usable clip roots | `migration_preserves_clips_through_a_symlinked_leaf`, `migration_retains_a_disconnected_custom_clips_folder`, `usable_stored_clips_are_available_when_the_default_is_unusable`. A temporarily missing custom folder remains selected. If Core cannot safely use an existing legacy folder, migration reports the failure and leaves the source intact for retry. |
| S5 | Deferred | A durable journal and recovery across changed legacy input remain open. |
| S6 | Deferred | Migration opens bounded regular files and rejects final symlinks. Legacy discovery diagnostics and unsupported encodings still need follow-up. |
| W1 | Deferred | The Windows production entry point remains an owner packaging decision. |
| W2 | Fixed | `damaged_windows_primary_uses_the_intact_backup`, `windows_json_rejects_incompatible_property_types`. Windows-format fixtures ran on Linux. |
| W3 | Deferred | Windows known-folder resolution and unavailable profile diagnostics remain open. |
| W4 | Deferred | Windows presence initialization, unsupported accents, and login-state reporting remain open. |
| W5 | Deferred | The shared Qt fixture now escapes native path separators. Native verification is pending. Windows test compilation encountered an existing Linux-only spool helper reference in a cross-platform test. |
