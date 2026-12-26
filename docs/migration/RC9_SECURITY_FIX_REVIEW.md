# RC9 B8 security fix re-review

Reviewed R4's six fixes and diagnostics commit `302f700` at `6cd1e12`. In this checkout `958aa0c` has one parent, `a0a9998`. The implementation diff is `958aa0c^1..958aa0c`. The pre-fix results below are source comparisons with the regression fixtures kept in place.

## Per-fix verdict

| Fix | Original scenario after the fix | Would the named tests fail before it? |
| --- | --- | --- |
| I1 | **Closed for successful app revoke when kernel access is removed.** Core advances the generation, closes and joins the old reader, then clears history. It publishes releases before the completion event. Reopen requires current kernel permission, and pending cleanup suspends a reader reset through this flow. [Input reset and completion](../../crates/core/src/ipc/input.rs#L61), [completion dispatch](../../crates/core/src/ipc/core.rs#L768), [worker stop](../../crates/input/src/evdev.rs#L105). | `revocation_closes_live_devices_and_clears_input_before_completion` would fail at the first pipe-close assertion with the old retry behavior. The fake denies only future opens. With the fix it also verifies old-edge rejection, cleared history, reopening only the permitted device, and closure on Off. It calls the completion handler directly. [Fixture](../../crates/core/src/ipc/input.rs#L350) |
| I4 | **Partial.** A failed ACL command now leaves retry inventory and reports exit 5. A clean removal says “removed,” and Settings shows Revoke for an installed rule or pending cleanup even with layout Off. Rule replacement, seat changes and device identity still limit cleanup. [Helper](../../linux/helper/input_setup/main.cpp#L258), [result mapping](../../crates/input/src/access.rs#L299), [view](../../apps/shadowless-app/src/system_page.rs#L144), [button](../../apps/shadowless-app/ui/pages/settings/input.slint#L126). | `failedAclCleanupPreservesInventoryForRetry` would see exit 0 and lose its rule inventory. `removal_has_distinct_success_and_pending_cleanup_outcomes` would see Granted on exit 0 and Failed on exit 5. `revoke_stays_available_with_layout_off_and_pending_cleanup` catches the old rule-only view logic once the fixture can parse pending state. Its installed-rule assertion would already pass in the view. That assertion does not exercise the old Slint layout guard. [Qt fixture](../../linux/tests/helper/tst_helper.cpp#L79), [outcomes](../../crates/input/tests/access.rs#L245), [app fixture](../../apps/shadowless-app/src/system_page.rs#L270) |
| I5 | **Closed for newly written Unix sidecars.** Exclusive creation requests `0600`, sets that mode before writing, and renames the same staging file on success. A failed create returns before cleanup. Existing sidecars retain their prior modes. [Write path](../../crates/input/src/recorder.rs#L151). | `sidecar_is_private_with_umask_0022` would see `0644` on the final file. `sidecar_does_not_unlink_an_existing_temp` would get the expected write error, then fail reading the file the old error path deleted. The mode test samples the published file. [Fixtures](../../crates/input/tests/sidecar.rs#L221) |
| C2 | **Foreign-UID feed admission closed on Linux.** Both accept loops check `SO_PEERCRED` before attachment, including connections queued before chmod. Unavailable or short credentials fail closed. The custom ancestry concern remains for socket placement and availability. [Accept path](../../crates/core/src/ipc/unix.rs#L104). | `foreign_uid_and_missing_credentials_are_rejected_before_attach` would reach the callback on the old unconditional attach path. It checks the injected gate and same-UID acceptance. Kernel credential retrieval and listener wiring are outside this fixture. [Fixture](../../crates/core/src/ipc/unix.rs#L244) |
| I3 | **Consent mismatch closed at the requested copy scope.** The checkbox and guide specify persistent model/class-wide read/write access for the active seat user. The guide also explains access by other programs and seat changes. [Checkbox](../../apps/shadowless-app/ui/pages/settings/input.slint#L118), [guide](../../docs/LINUX_INPUT_ACCESS.md), [Spanish catalog](../../apps/shadowless-app/i18n/es/LC_MESSAGES/shadowless-app.po). | `consent_copy_describes_model_class_seat_and_persistence` would fail on missing scope in the old English copy. It checks the Spanish entry exists under the current msgid. The Spanish text was reviewed separately from that assertion. [Fixture](../../apps/shadowless-app/src/system_page.rs#L278) |
| U2 | **Shared-folder scenario closed for a protected AppImage on Linux.** The opened destination directory must belong to Core's UID and have neither group nor other write bits. Staging uses exclusive `0600` creation. The descriptor's bytes are hashed before applying the old mode and renaming through the pinned directory. [Installer](../../crates/update/src/lib.rs#L163). | `install_rejects_group_or_other_writable_directory` would succeed on `02775` or `0707` where refusal is expected. `install_verifies_the_bytes_copied_into_staging` rewrites the same source inode with equal-length bytes after verification. Old code would publish them. `install_does_not_unlink_an_existing_temp` would delete the colliding entry after failed create. [Digest fixture](../../crates/update/src/lib.rs#L359), [directory and collision fixtures](../../crates/update/tests/update.rs#L215) |

## Input, helper and IPC findings

- **Medium · I4 retry can clear another user's failed cleanup.** The pending file stores model/class rules, with no UID. If A's ACL removal fails and B later runs a successful retry, the helper applies the retry to B's UID and deletes the inventory. A's ACL can survive a reported success. A normal same-UID partial failure keeps the complete inventory, so successful nodes can be visited again. Install is blocked while pending. The earlier active-seat UID, rule replacement and node identity gaps still apply. Install overwrites its old rule without reconciling the dropped triples. ACL cleanup matches vendor/product and later addresses `eventN`, omitting the class and a final node identity check. [ACL scan](../../linux/helper/input_setup/main.cpp#L174), [mutations](../../linux/helper/input_setup/main.cpp#L255)
- **Medium · I4 partial failure can show misleading state.** A directory sync error after renaming to pending yields exit 3 with pending inventory on disk. The generic message says nothing changed. A reload failure with pending sends a pending message paired with `AppliedNeedsReload`. The app refreshes state after the command and again after completion, so the button recovers when the files are readable, including after restart. It still offers Grant during pending cleanup even though the helper refuses it. With a missing helper or pkexec, Revoke is visible but disabled and the missing-dependency copy takes precedence over the pending explanation. [Helper ordering](../../linux/helper/input_setup/main.cpp#L269), [message mapping](../../crates/input/src/access.rs#L306), [app event refresh](../../apps/shadowless-app/src/worker.rs#L594), [view gates](../../apps/shadowless-app/src/system_page.rs#L156)
- **I1 race boundary.** An edge handled before `InputAccessDone` can still be published while authorization runs or completion is queued. From the reset onward only Core's loop changes the generation and publishes live edges. An old worker can still record or queue an edge during join, but history is cleared after join and its queued generation is rejected. The fresh worker can enqueue while releases are sent. Its messages are handled after the reset handler returns. Out-of-band helper revocation has no equivalent completion message. [Reader callback](../../crates/core/src/ipc/input.rs#L104), [reset](../../crates/core/src/ipc/input.rs#L61), [dispatch](../../crates/core/src/ipc/core.rs#L768)
- **Medium · I1 HUD can retain a down key across feed loss.** On an intact feed, synthetic ups clear accepted downs even if an old up was dropped from the Core inbox. A slow HUD can be evicted before its synthetic up arrives. The overlay retains `held` and partial line data at EOF, and reconnect config only clears keys for a changed layout. A revoked key can stay lit during the same capture/layout after reconnect. A still-permitted key may legitimately light up again after the restart because the initial device snapshot can emit a down, despite the comment beside the scan. [Backpressure](../../crates/core/src/ipc/core.rs#L1551), [HUD config and edges](../../apps/overlay-layer/src/main.rs#L309), [EOF](../../apps/overlay-layer/src/main.rs#L587), [snapshot](../../crates/input/src/evdev.rs#L526), [aggregation](../../crates/input/src/keymap.rs#L175)
- **Low · I1 whole-history reset and repeated reopens.** Every accepted remove or layout change drops all held state and sidecar history, including permitted devices and an in-flight replay save. Events are aggregated per input ID, with no device provenance to subtract. Whole-history reset is the small privacy-preserving choice. Hotplug and ordinary grants/retries rescan the existing worker. Duplicate requests are serialized, but completed no-op removes or successive layout edits each restart it and reset scan backoff. The stop pipe closes even if retries filled it, and input reads are bounded per poll turn. There is no autonomous restart loop in this change. [Reset/retry](../../crates/core/src/ipc/input.rs#L198), [request serialization](../../crates/core/src/ipc/input.rs#L241), [evdev scan and stop](../../crates/input/src/evdev.rs#L230), [history](../../crates/input/src/session.rs#L164)
- **C2 compatibility.** Normal app, overlay-layer and CLI launcher connections inherit the same effective UID as Core. Detached launch uses `setsid` and leaves credentials alone. Root-run CLI against user Core or differently mapped user namespaces can fail, as the UID boundary requires. In-process IPC fixtures using `attach_io` bypass the Linux check. Run one native same-UID admission test on each feed to cover the real credential lookup. [Launcher](../../crates/core/src/launcher.rs#L154), [CLI control connection](../../crates/core/src/launcher.rs#L350), [client](../../crates/client/src/lib.rs#L235), [overlay connect](../../apps/overlay-layer/src/main.rs#L556), [fixture seam](../../crates/core/src/ipc/core.rs#L152)

## U2 destination behavior

- **Pinning confirmed.** A harmless temp-directory probe opened a dirfd, moved the directory, created a substitute at the original pathname, and renamed staging via `/proc/self/fd/<dirfd>/…`. Only the moved directory changed. The fd is live through publication and both operands resolve to that directory on Linux. This protects operations after open. The code does not validate all ancestors or guarantee that a later launch through the original pathname reaches that same directory. [Directory lifetime and rename](../../crates/update/src/lib.rs#L174)
- **Medium before updater enable · Final mode.** The old mode is restored after hashing and before rename. If the old AppImage itself is group- or other-writable, the staged inode becomes writable by that group or other users after verification when they can traverse the directory. That AppImage was already unsafe to execute. Refuse externally writable executable modes or remove the write bits before publication. [Final mode](../../crates/update/src/lib.rs#L223)
- **Low before updater enable · Refusal UX.** A normal AppImage's read-only FUSE payload mount is separate from its outer `APPIMAGE` file. Updating that outer file works on a writable FUSE-backed folder if its owner/mode and filesystem operations meet the checks. A truly read-only destination, unsupported chmod/rename, or inaccessible procfs fails before commit and preserves the old file. A folder created under umask `002` is refused even with a per-user group. The message explains owner-only write access, but appears after the download and gives no relocation hint. Preflight with the same check, retain the pinned install-time recheck, and suggest moving the AppImage to a user-owned folder without group/other write. [Startup target](../../crates/core/src/ipc/update.rs#L37), [directory refusal](../../crates/update/src/lib.rs#L163), [download ordering](../../crates/update/src/lib.rs#L305)

## Diagnostics redaction

**Medium · Private path components and filenames can reach exported text.** The following are synthetic inputs checked against the current sanitizer. Tail scanning stops after eight tokens and relies on path separators or short ASCII extensions to guess the end. It can also consume unrelated text through a later filename-like token. [Sanitizer](../../crates/diagnostics/src/lib.rs#L116)

| Input form | Result |
| --- | --- |
| `output=/clips/one two three four five six seven eight nine ten.mp4` | Leaks `two three four five six seven eight nine ten.mp4`. |
| `saved /clips/Private Recording` | Leaks `Recording`. |
| `output: /clips/Private Client Folder; recording stopped` | Leaks `Client Folder`. The label and separator provide no filename boundary to the sanitizer. |
| `output="/clips/Private Recording.mp4" size=15` | Leaks the full path. The `key=value` branch expects an unwrapped replacement and the first token includes the opening quote. |
| `output: C:\Users\Sample Person\Clips\Private Draft` | Leaks `Draft`. |
| `saved /clips/機密 家族.録画` | Leaks `家族.録画`. Unicode basenames with ordinary ASCII extensions can still match. |
| `saved file:///clips/Confidential%20Meeting.mp4` | Redacts the whole URL token. `path:file:///clips/Confidential%20Meeting.mp4` leaks the URL because it starts inside an unrecognized token. |
| `engine-audio finalized file="Private Recording.mp4" streams=2` | Leaks the entire basename. It is already quoted, but `file` is not a recognized protected field. |
| `settings output_root=%2Fclips%2FConfidential%20Folder` | Leaks the whole encoded value from a first-party settings field. |

- **Producers and export.** Settings in the Rust app picks a destination and sends `diagnostics export`. The app's export status and stderr are outside the bundle ring. Core assembles report fields and its recent `notice!` lines. Examples are spool/recovery paths, marker journal paths, and capture command errors. The settings report includes percent-encoded `output_root`. GSR stdout/stderr are parsed into typed events and text diagnostics by the adapter. Core puts selected diagnostics, capture errors and audio events into `EngineLog`, which writes to the same ring. Typed finalization/terminal messages already quote a filename. Some GSR error messages already single-quote a path. `build_entries` sanitizes both report and log, and `write_bundle` serializes supplied entries. [App export](../../apps/shadowless-app/src/worker.rs#L877), [Core report](../../crates/core/src/ipc/core.rs#L429), [settings encoding](../../crates/core/src/settings.rs#L303), [marker example](../../crates/core/src/ipc/markers.rs#L309), [GSR adapter](../../crates/gsr-adapter/src/process.rs#L165), [engine event](../../crates/core/src/ipc/core.rs#L1500), [typed logs](../../crates/core/src/engine_log.rs#L73), [bundle API](../../crates/diagnostics/src/lib.rs#L253)
- **Smallest design.** Omit private settings fields from the report before rendering. At first-party Core/engine producers, replace each typed path or basename with a placeholder for the support ring, or emit a consistent `path="…"` / `file="…"` field with escaped quotes and backslashes. Redact that entire field before applying other filters and before truncating the value. Reuse engine quoting where it exists and preserve the event kind, error code and counters. For free text, pass known home, current/recent clips roots, config and runtime paths, and known recording paths from the callers that own them. Match longest first with component boundaries, using the producer's literal, debug-escaped or percent-encoded spelling. Exact file substitution helps, but root substitution alone leaves private descendants and can hide the path from later scanning. Use known prefixes to identify the whole value where delimiters are reliable. For ambiguous first-party path messages, export the stable event and omit the ambiguous detail. Keep existing secret, URL, address and identity filters for free text.
- **Test shape.** Assert absence of private components in both ZIP text entries and presence of adjacent status fields. Cover the table, nested roots and near-prefix collisions, previous output roots, quoted/escaped paths with spaces, quotes or backslashes, encoded settings and file URLs, no extension, Unicode, multiple paths per line and a missing closing quote at a truncation boundary. Retain a plain log fixture with ordinary words and a later dotted token so redaction preserves useful context.

## Ranked fixes and B8 verdict

1. **Fix retry ownership and result reporting before signing off I4.** Persist the cleanup UID with the pending inventory, keep the inventory on partial failure, and report pending uniformly from the observed state. Test two synthetic UIDs, two nodes with partial success, reload/settle and sync failure, and a successful retry across helper restarts. Exercise the app's visible and enabled actions with layout Off, helper unavailable, cleanup pending, and cleanup finished. Cover replacement of a model/class separately before claiming complete grant reconciliation.
2. **Redact first-party path fields before RC9 diagnostics are called sanitized.** Cover the Core export path with synthetic engine log events and encoded settings. Use the structured fixtures above before expanding the generic heuristic.
3. **Reset overlay held state and the receive buffer on stream loss.** Test a held key, subscriber eviction before the synthetic up, then a reconnect with the same layout and capture. Keep the Core generation guard. Add a fake nonempty snapshot after reopen and assert the old ups are followed only by downs from currently permitted devices.
4. **Keep public updates off.** Before enabling, cover the signed manifest and version floor (U1/U3), U4/U5, destination ancestry and final-mode checks. Test folder relocation, the pinned rename after an ancestor move, read-only/FUSE errors and umask `002` refusal with an inert local payload. C2 ancestry, C1 and I2 remain open.

**Ponytail.** Keep the join, generation check, private staging, digest, and peer gate. Clear the HUD once at disconnect. Validate the installed helper inventory once, collecting triples for status/remove on that pass. Derive the UI's pending outcome and actions from the durable state instead of split result/message branches. For known diagnostics paths, redact fields at the producer and avoid enlarging the eight-token search.

**B8 verdict.** The app-driven stale-descriptor blocker is closed when ACL removal actually denies reopen. The updater remains outside the RC9 surface under owner decision #9. Hold B8 sign-off for the false-success cleanup retry and first-party diagnostics leaks. The original I4 seat and replacement limitations should stay explicit even after fixing retry ownership.

## Verification

- Requested five-crate suite ran offline with `--no-fail-fast` and writable scratch XDG directories. **404 passed, 10 sandbox failures**. Native reference from Opus is 413 passing. Local pathname `AF_UNIX` bind returned `EPERM` in a direct probe. Some lifecycle cases return early when binds are unavailable. [Lifecycle guard](../../crates/core/tests/lifecycle.rs#L27)
- **Bind-blocked** `launcher::tests::{a_busy_0_3_with_a_full_accept_queue_is_still_detected,a_running_0_3_instance_is_never_taken_over,a_running_core_receives_each_command_and_background_is_a_no_op,the_pre_rename_build_is_detected_too}` and `presence::tests::talks_to_a_fake_discord`.
- **Sandbox ancestry-blocked** `launcher::tests::{a_held_launch_lock_refuses_a_second_start,a_start_launches_core_then_the_app_and_shows_the_dashboard,cold_start_waits_for_a_core_that_is_still_starting,commands_that_need_a_running_instance_do_not_start_one,development_launches_never_touch_the_production_identity}`. The sandbox exposes `/tmp` with an unmapped owner.
- Helper README build and Qt suite passed **11/11** both normally and under `unshare -r`, using scratch roots and fake commands. Diagnostics crate passed **6/6**. No elevated or real-device testing was performed. App UI, native named-socket admission, physical revocation and real read-only/FUSE install behavior were assessed from source.

## Fix status (rc9secfix2)

| Finding | Change | Regression evidence |
| --- | --- | --- |
| I4 retry ownership | The helper writes the cleanup UID into the rule inventory before renaming it to pending, then keeps the complete inventory until cleanup succeeds. A retry from another UID is refused because the request authorizes revocation for the caller. Older pending files without a recorded UID are preserved for administrative reconciliation. | `failedAclCleanupPreservesInventoryForRetry` reproduced false success by UID 1001 after partial cleanup by UID 1000. It now checks both node attempts, preservation on refusal, and a successful retry by UID 1000 in a fresh process. `ownerlessPendingInventoryIsPreserved` covers the legacy format. |
| I4 pending state | A directory sync failure after the rule moves to pending returns exit 5. Rust reports `CleanupPending` from the pending file or helper-reported state. Settings hides Grant and shows Revoke while pending, including with layout Off. Revoke requires the helper and authorization launcher. The pending explanation takes precedence when either is unavailable. | `directorySyncFailureReportsPending` reproduced exit 3 and now covers sync and settle failures. The reload test checks that exit 4 includes pending state. `pending_inventory_takes_precedence_over_sync_and_reload_errors` and `input_actions_follow_pending_cleanup_even_with_layout_off` reproduced the incorrect result and Grant eligibility. |
| I1 HUD feed loss | A feed disconnect clears held keys and the partial line, then marks the HUD for redraw. The Core worker join, generation check, private staging and peer gate are preserved. | `evicted_feed_clears_held_keys_before_same_layout_reconnect` reproduced a stuck down at EOF and now checks the same layout and active replay after reconnect. The Core revocation fixture uses a nonempty held-key snapshot after reopening the permitted device and rejects the stopped worker's queued edge. |

The original I4 active-seat, rule-replacement and device-identity limitations remain outside this follow-up.

| Verification | Result |
| --- | --- |
| Rust workspace | 481 passed, 10 sandbox-blocked, 1 ignored. The Opus baseline was 490 passed before the new input regression. |
| App with `mpv` | 102 passed, 2 sandbox-blocked, 1 ignored. |
| Overlay layer | 2 passed. |
| Helper and Qt | All three targets built. 13 passed normally and 13 under `unshare -r`, using fake roots and commands. |
| Windows MSVC workspace check with tests, excluding `gsr-adapter` | Passed offline. |

- Unix socket bind blocked `launcher::tests::a_busy_0_3_with_a_full_accept_queue_is_still_detected`, `launcher::tests::a_running_0_3_instance_is_never_taken_over`, `launcher::tests::a_running_core_receives_each_command_and_background_is_a_no_op`, `launcher::tests::the_pre_rename_build_is_detected_too` and `presence::tests::talks_to_a_fake_discord`.
- The sandbox's `/tmp` ancestry blocked `launcher::tests::a_held_launch_lock_refuses_a_second_start`, `launcher::tests::a_start_launches_core_then_the_app_and_shows_the_dashboard`, `launcher::tests::cold_start_waits_for_a_core_that_is_still_starting`, `launcher::tests::commands_that_need_a_running_instance_do_not_start_one` and `launcher::tests::development_launches_never_touch_the_production_identity`.
- Private D-Bus socket bind blocked `tray::linux::tests::dropping_the_tray_releases_its_bus_name_immediately_on_a_quiet_bus` and `tray::linux::tests::the_item_registers_with_a_host_that_was_already_there_and_with_one_that_appears_later`.

**Opus verification (2026-12-11).** I read the root helper diff line by line:
- Every path into `revokeAcls` now carries a validated UID (`from_chars` with an exact round-trip).
- The UID is recorded before the rule is retired.
- A retry from a different UID is refused, and so is an inventory without a UID.
Native results: workspace 491/0, app 104, overlay 2, helper Qt 13/13 (plain and under `unshare -r`), `-Werror` build
clean, MSVC `--tests` green. Low edge, documented and not changed: a direct root run without `PKEXEC_UID` records
UID 0, so a later user retry is refused and needs root.

## Final re-review (rc9sec3rev)

**Hold B8.** The nine original diagnostics cases are closed. First-party logs still leak private names, and one post-cleanup error can leave the Core reader open. The pending UID, pending UI, and HUD disconnect fixes close their original cases.

Reviewed `0867785` and `2774643^..2774643`. The latter is the direct follow-up diff because `2774643` has one parent here. The adjacent RC9 readiness entry records the diagnostics fix.

| Original leak case rerun | `sanitize_line_with` at `0867785` |
| --- | --- |
| Long keyed output path | `output=<path>` |
| Extensionless recording | `saved <path>` |
| Colon field with semicolon | `output=<path>; recording stopped` |
| Quoted output | `output=<path> size=15` |
| Spaced Windows profile and draft | `output=<path>` |
| Unicode basename and extension | `saved <path>` |
| Embedded `path:file://` and standalone `file://` | `path=<path>` and `saved file=<path>` |
| Quoted engine basename | `engine-audio finalized file=<path> streams=2` |
| Encoded settings output root | `settings output_root=<path>` |

| New synthetic case | Observed output |
| --- | --- |
| Root at line end, `using /home/alex` | `using <path>` |
| Root inside `https://support.invalid/home/alex/Case%20Notes; status=ok` | `<url>>; status=ok`. The path is gone. The extra `>` is cosmetic. |
| Near-prefix sibling, `saved /home/alex-backup/Private Draft; status=ok` | `saved <path> Draft; status=ok`. The root match correctly excludes the sibling. The unknown-root fallback leaks `Draft`. |
| Encoded Windows `C%3A%5CUsers%5CSample%20Person%5CClips%5CPrivate%20Draft` and quoted debug `"C:\\Users\\X\\Clips\\Private Draft"` | Both redact fully and preserve the following `status=ok`. |
| Two roots, `/home/alex` and `/mnt/capture/Private Clips` | Quoted values give `copied "<path>" to "<path>" status=ok`. Bare values give `copied <path>`. |
| 420 characters through a quoted path | The full input redacts before the cap and retains the status. Input pre-cut at 420 inside `/home/alex/Privat` exports `saved "<path>` after the padding. Both outputs hide the partial path. |

- **Remaining leaks.** A real engine field shape, `file="Private \"Confidential Draft\".mp4" streams=2`, leaves `Confidential Draft` visible because the field ends at the first escaped quote. Bare `/home/alex/Alice's Confidential Draft` leaks from the apostrophe. The marker-journal producer's bare path leaks `Confidential Draft.mp4` after a comma in `Client, Confidential Draft.mp4`, even under a known root. [Field scanner](../../crates/diagnostics/src/lib.rs#L73), [engine formatter](../../crates/core/src/engine_log.rs#L74), [marker journal](../../crates/core/src/ipc/markers.rs#L309)
- **Over-redaction.** Bare `recovery copy /home/alex/Private Draft failed: EACCES bytes=16` becomes `recovery copy <path>`. The spool-scan message loses `permission denied (os error 13)`. `routing id=mirror/home/alex state=ready retries=1` becomes `routing id=mirror<path>`, so an embedded slash sequence in a non-path identifier can start a match. Conservative removal of an ambiguous free-text tail is acceptable. Losing first-party error codes and counters is avoidable. The field pass also turns `file=none success=false reason=timeout streams=0` into `file=<path>`. [Root scanner](../../crates/diagnostics/src/lib.rs#L181), [spool scan](../../crates/core/src/ipc/recovery.rs#L292), [terminal formatter](../../crates/core/src/engine_log.rs#L109)

| Helper fault matrix on fake roots | Observed state, status and retry |
| --- | --- |
| Clean install/remove and repeated remove | Exit 0. Status lists the installed triple, then returns empty. |
| Install write / directory sync / reload or trigger failure | Exit 3 absent / exit 3 installed / exit 4 installed. Status agrees with disk and install retry succeeds. The exit 3 copy is misleading after the rename. |
| Remove write or retirement rename failure | Exit 3 installed, with zero ACL calls. Status still lists the rule and a new remove succeeds. |
| Remove sync after retirement / reload or trigger / settle or one of two ACL calls fails | Exit 5 / 4 / 5, all pending. Status reports pending. Install and UID 1001 retry refuse without ACL calls. UID 1000 retry in a fresh process clears inventory. |
| Legacy ownerless pending / malformed caller UID | Exit 5 preserves legacy inventory. Exit 2 preserves the installed rule for a malformed caller UID. |
| Remove sync after deleting pending inventory | Exit 3 absent after both ACL calls succeed. Status is empty and repeats exit 0. The existing `Failed` mapping says nothing changed and Core skips the live-reader reset. [Helper](../../linux/helper/input_setup/main.cpp#L318), [result and copy](../../crates/input/src/access.rs#L306), [Core reset](../../crates/core/src/ipc/input.rs#L204) |

**I4 and I1.** The original retry ownership and pending reporting are closed for recorded UIDs. The Settings bindings hide Grant and show Revoke even with layout Off, disabled when the helper or pkexec is unavailable. The isolated HUD probe cleared held keys and the partial frame on EOF and fatal read error, then received a clean same-layout reconnect snapshot. WouldBlock and Interrupted preserve state. The existing seat, rule-replacement and node-identity limits still apply. [Settings](../../apps/shadowless-app/ui/pages/settings/input.slint#L102), [HUD](../../apps/overlay-layer/src/main.rs#L526)

1. **Redaction.** Reuse the escape-aware quote scanner for keyed values, quote first-party paths at the producers, and preserve structured status fields including those after `file=none`. Add the escaped basename and comma/apostrophe fixtures.
2. **Revocation.** Report the post-unlink sync failure distinctly so Core resets the reader and Settings reflects observed removal with uncertain durability. Cover that sync separately from the one after retirement.
3. **Free-text fallback.** Keep the remaining near-sibling limit explicit. Tighten left-boundary matching for embedded identifiers and remove the stray URL bracket.

Executed synthetic sanitizer, HUD reader and fake-root helper probes in memory with LLVM because the requested scratch directory was read-only. The helper fault hooks intercepted all external calls. UI and Core completion wiring were reviewed from source. Native Qt, live authorization/device testing and the full workspace suite were outside this run.

**Fix status (Opus, after rc9sec3rev).** All three ranked items are fixed, each with a test that failed first.
1. Redaction:
   - keyed quoted values use the escape-aware scanner;
   - `file=none` / `null` / `-` keep the value and the fields after it;
   - a literal root only starts at a left boundary (no `mirror/home/x`, no root inside a URL, so no stray `>`);
   - an apostrophe no longer ends a bare path under a known root;
   - the marker-journal producer quotes its path (commas stay inside);
   - a known root inside a `file://` URL with spaces is still removed.
2. Revocation: a failed directory sync *after* the cleanup finished (ACLs revoked, inventory unlinked) now reports
   the removal (exit 0), so Core resets the reader. A lost unlink returns as pending and a retry repeats the
   idempotent cleanup. New fault hook `fail-directory-sync-after-cleanup`; helper Qt 14/14, plain and under `unshare -r`.
3. Free text: the near-sibling limit under unknown roots is kept on purpose (heuristic fallback). Losing error codes
   after an ambiguous bare path is accepted as conservative.
Not changed: the install-side message "nothing was changed" after a post-rename directory sync failure (low, filed for
0.4.1). Gate: workspace 504/0, app 104, MSVC `--tests` 0 errors.

## d1a7b1b check (rc9sec4rev)

**Hold B8.** Two redaction regressions expose filename text. The helper now resets Core's reader on successful live removal, with uncertain durability after the final sync fails.

1. **Sentinel leaks.** Standalone `file=none`, `file=null` and `file=-` preserve following status fields, and `file=- /home/alex/X` becomes `file=- <path>`.
   With any of the three sentinels before `/mnt/other/Private Draft`, `Draft` survives. A relative value such as `file=- ../Private Draft` survives whole. The parent redacted both. [Key scanner](../../crates/diagnostics/src/lib.rs#L113)
2. **Left boundary leaks on prefixed absolute paths.** The identifier and HTTP bracket cases are fixed. Paths after `=`, `:`, `(`, quotes, `\\?\` and `file://` redact, including a `file://localhost` case.
   With only `/home/alex` configured, `saved /run/host/home/alex/Private Draft; status=ok` now exports `saved <path> Draft; status=ok`. The parent hid the basename. [Root scanner](../../crates/diagnostics/src/lib.rs#L205)
3. **Quoted context loss.** Bare apostrophes, escaped keyed quotes (both styles), and the marker producer's quoted comma case are closed. An ordinary single-quoted absolute path preserves following fields.
   For a single-quoted `file://` or `\\?\` value with a known root, the scanner swallows the closing quote and `status=ok` because the prefix separates the root from the opening quote. The parent preserved the status. [Root quote detection](../../crates/diagnostics/src/lib.rs#L214), [marker producer](../../crates/core/src/ipc/markers.rs#L309)
4. **Helper.** Injected final-sync EIO after two fake ACL calls returned exit 0 and absent inventory. This reaches Core's reader reset. Simulating a lost unlink restored pending state, refused a different UID, and allowed the recorded UID to retry.
   Success accurately reports live removal after retirement sync, reload/settle, ACL cleanup and unlink succeed. It cannot certify durable completion. The old reader-reset hold is closed, but the requested distinct durability outcome is missing. [Helper](../../linux/helper/input_setup/main.cpp#L322), [Core](../../crates/core/src/ipc/input.rs#L204)

Reran the rc9sec3rev synthetic sanitizer cases on d1a7b1b and its parent in memory. The nine original leak cases still redact. The unknown-root sibling tail and loss of recovery/spool diagnostics after ambiguous bare paths remain as documented. Helper checks used fake roots and intercepted commands. Crash recovery was simulated.

**Fix status (Opus, after rc9sec4rev).**
- **Items 1–3 fixed**, each with a test that failed first (`rc9sec4rev_regressions_stay_closed`):
  - a path-field sentinel is honoured only when every following word is a plain `key=value` field;
  - a known root that continues an absolute path (`/run/host/home/x`) matches again, while identifiers and URLs
    still do not;
  - the opening quote is found across a `file://`, `file://localhost` or `\\?\` prefix, so the fields after the
    closing quote survive.
- **Item 4 accepted as is (owner may overrule).** Success reports what was observed: access revoked and the
  inventory unlinked. If the unlink is lost in a crash, the inventory comes back as *pending*. Status and Settings
  then show "removal incomplete", and only the recorded UID's retry repeats the idempotent cleanup. So the
  uncertain durability resolves itself and needs no separate outcome. A distinct exit code would need a new
  AccessResult and UI copy, which is 0.4.1 polish if wanted.
- Gate: workspace 505/0, MSVC `--tests` 0 errors.

## Fail-closed diagnostics review (rc9diagrev)

**Hold B8 diagnostics at `a7b64f7`.** Synthetic checks reproduced private values in both ZIP entries.

1. **Settings in `report.txt`.** The report reuses the IPC settings line and masks only input and output audio device IDs. `app_audio=FixtureApp` and `capture_source=monitor:FixtureMonitor` survived in the ZIP. Routes, groups, disabled apps, rule patterns, choice-map keys, GPU IDs and the encoded output root also reach the report builder. The ZIP masked the synthetic known output root. Use an allowlist of fields and report counts or selection kinds for the rest. [Report](../../crates/core/src/ipc/core.rs#L437) · [Settings](../../crates/core/src/settings.rs#L390) · [Audio settings](../../crates/core/src/settings/audio.rs#L83)
2. **Audio JSON in `report.txt`.** `Microphone.source=FixtureMicrophone`, `AppFailed.reason=FixtureRouteReason`, `FinalizeFailed.path=FixtureFinalizeName` and a layout issue with `path=FixtureLayoutName` and `reason=FixtureLayoutReason` survive the key filter and appeared in short ZIP fixtures. The filter strips app names and endpoint IDs, but leaves these strings. A synthetic Windows host fallback `FixtureHostFallback` also survives in `effective.fallback`. The Windows reader checks only length, although the bundled host emits fixed codes. [Key filter](../../crates/core/src/ipc/core.rs#L125) · [Audio state](../../crates/core/src/ipc/audio.rs#L201) · [Event producers](../../crates/core/src/ipc/audio_layout.rs#L59) · [Windows readback](../../crates/core/src/engine_host/replay.rs#L548)
3. **String values that look numeric in `log.txt`.** The portal callback's synthetic string ID `"8675309"` produced `Shadowless: portal delivered shortcut 8675309` in the ZIP. The callback receives a string and the renderer has no type or provenance information. `"Fixture (os error 8675309)"` also preserves the digits as an OS code. A delimiter inside an argument breaks the whole-value guarantee. With template `x {} b {}` and arguments `("8675309 b FixtureName", 7)`, the renderer produces `x 8675309 b <…>`. [Portal callback](../../crates/core/src/shortcuts_linux.rs#L40) · [Renderer](../../crates/diagnostics/src/lib.rs#L53)

**Notice coverage.** Ran all 27 literal call-site templates with synthetic arguments, including the three test calls. Ordinary private text was dropped in every case.

- Capture, Core, recovery, media, spool and input sites mostly carry error text. Recovery also has a displayed root, markers have two Debug paths plus a reason, and the audio fallback site carries a whole message. The shortcut sites carry action IDs and one Debug error. The mixed-stream line and engine cap use fixed text, with a generated timestamp on the cap.
- Windows console registration retains a real typed OS error's code in the probe. The migration site's single `{result}` drops the whole migration outcome string along with its detail.
- `{:?}` and `{:#?}` string fixtures with distinct delimiters redacted. Zero padding preserved numbers, space padding hid them, and string precision retained a numeric prefix (`{0:.7}` on `"8675309FixtureName"`). Positional, named and repeated args, including dynamic width, behaved by rendered order. Spaces inside an argument could consume delimiters and hide later counts. Adjacent placeholders redacted, doubled braces survived, and an initial literal mismatch redacted. A matching prefix still retained its numeric fragment with trailing text after the final literal.

**Engine and report coverage.** The two direct production `record` callers Debug-quote command, error and diagnostic strings. `audio_event` skips spool paths, quotes app names, reasons, basenames, mic source and terminal names/reasons/status, and emits typed mode, kind, numbers and booleans. The unquoted degradation reasons come from fixed producer literals. Suppression uses static event kinds and counts. Ran all ten audio variants and both direct caller shapes with synthetic strings containing quotes and Unicode. [Engine formatter](../../crates/core/src/engine_log.rs#L30) · [Direct callers](../../crates/core/src/ipc/core.rs#L1127)

`AudioNotices` feeds state snapshots via `degradation` and `clip_layout_issues`. The matching dynamic events separately reach the engine ring through `audio_event`. Layout issues and the notice snapshots have no ring path. [Notice storage](../../crates/core/src/ipc/audio.rs#L11) · [Core dispatch](../../crates/core/src/ipc/core.rs#L1497)

The remaining report lines carry compile-time version/platform, a payload-free capture state enum and replay/recording flags. Capabilities Debug contains only booleans, optional integers, structured `EngineInfo` and payload-free permission enums. Error lines keep variants. Linux input status keeps the validated built-in layout, fixed source code and booleans, replacing nonempty error detail. [Report](../../crates/core/src/ipc/core.rs#L437) · [Capability types](../../crates/contracts/src/lib.rs#L23) · [Input status](../../crates/core/src/ipc/input.rs#L172)

**Support.** Keep fixed shortcut action names, migration outcome and migrated count, and typed error kinds or raw OS codes. Audio summaries can keep event kinds, counts and mic availability.

Ran the Rust renderer, engine log and ZIP writer in memory, with extracted source filters and synthetic settings/audio fixtures. The fixture used a minimal JSON value adapter. Core IPC and Windows were traced in source. Scratch was read-only and PowerShell was unavailable. The legacy sanitizer was outside review scope.

**Fix status (Opus, after rc9diagrev).** Every item is now fail-closed at its source, each with a test that failed
first:
1. **Settings:** the report shows only an allowlist of keys with enum or number values. Chosen sources, GPUs,
   devices, apps, routes, groups, rules, choices and the output root show only `<set>`. Unknown keys are counted
   (`other_fields=N`).
2. **Audio:** the report keeps Core's top-level booleans and numbers. Every string becomes `<…>`, and every list or
   object becomes its size. The key-based `redact_identifiers` is removed.
3. **Renderer:** a literal that occurs twice in the remaining text makes the split ambiguous, and every later
   value is hidden. An OS error code must have at most 4 digits.
4. **Shortcuts:** the sites log only the fixed action name (`shortcuts::action_name`, otherwise `<…>`) and the
   error variant name.
Documented limit: a free-text argument made only of digits is still shown. Producers pass typed numbers or fixed
names. Gate: workspace 513/0, MSVC 0 errors.

## acdd533 re-check (rc9diag2)

**Hold B8 diagnostics on finding 3.**

1. **Settings closed.** `report_settings` and `report.txt` hid the fixture app, monitor, GPU, endpoints, routes, groups, rules, app choices, shortcut binding and encoded output root.
2. **Audio closed.** `audio_summary` and `report.txt` hid the fixture microphone source, route reason, finalize path, layout path/reason and host fallback. Counts and readiness survived.
3. **Renderer partially closed.** The portal and Core hide shortcut ID `8675309`. The repeated ` b ` delimiter and the seven-digit fake OS code also redact. A synthetic `BackendError::Transient("Fixture (os error 4321)")` at replay-on-launch still writes `Shadowless: replay on launch: <…> (os error 4321)` to `log.txt`. The renderer accepts the suffix of an arbitrary string as a typed OS code. [Renderer](../../crates/diagnostics/src/lib.rs#L107) · [Replay notice](../../crates/core/src/ipc/core.rs#L623)

The short-code leak reproduced on the parent too. No new private-text path surfaced in the ZIP fixtures. The documented bare-digit limit also reproduced with a synthetic error containing only `8675310`.

Executed the extracted Core helpers and notice sites with a minimal JSON value adapter, and opened both entries from the real ZIP writer. The scratch directory was read-only, so the harness ran in memory. Coverage is limited to synthetic fixtures.

**Fix status (Opus, after rc9diag2).** The renderer no longer keeps any `(os error N)` code. Inside free text such a
code cannot be told apart from a real one, so the whole value is `<…>` (test: `rc9diagrev_renderer_cases_stay_redacted`).
Remaining documented limit: a free-text argument made only of digits is still shown. Gate: workspace 513/0, MSVC 0.

## 0bb7725 confirmation (rc9diag3)

**Closed.** The rc9diag2 replay-on-launch fixture `Transient("Fixture (os error 4321)")`
produced `Shadowless: replay on launch: <…>` in `log.txt`. No fixture digits reached either ZIP entry.
`report.txt` matched the control without the notice byte for byte.
`git show 0bb7725` shows no new path. The removed suffix exception now falls through to full redaction.
