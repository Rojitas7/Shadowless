# Persistent Linux KMS helper

## Current behavior

**CONFIRMED** means the cited repository file establishes the behavior by
inspection. **HYPOTHESIS** marks the proposed native integration. The Python
fixture exercises the lifecycle and verification rules in a temporary tree.

- **CONFIRMED.** Shadowless builds GSR with `-Dcapabilities=false`. Its wrapper
  copies the helper and private libraries to a fresh user-owned directory per
  recorder process and exports `SHADOWLESS_GSR_KMS_SERVER`. The managed GSR
  client accepts that absolute path, checks the permitted `CAP_SYS_ADMIN` bit
  and takes the `pkexec` branch for unprivileged native KMS starts without it.
  [build.sh:7–14](../../linux/engine/build.sh#L7-L14),
  [launch-recorder:8–18](../../linux/engine/launch-recorder#L8-L18),
  [kms_client.c:218–264](../../linux/third_party/gpu-screen-recorder/kms/client/kms_client.c#L218-L264),
  [kms_client.c:298–315](../../linux/third_party/gpu-screen-recorder/kms/client/kms_client.c#L298-L315)
- **CONFIRMED.** The upstream Meson post-install hook applies
  `cap_sys_admin+ep` to `${MESON_INSTALL_DESTDIR_PREFIX}/bin/gsr-kms-server`.
  The grant is one capability in the file's permitted set with the effective
  flag enabled. `CAP_SYS_ADMIN` itself has broad scope. The native helper opens
  the DRM device and passes exported frame buffer descriptors to the recorder
  over a Unix socket.
  [meson_post_install.sh:3–5](../../linux/third_party/gpu-screen-recorder/extra/meson_post_install.sh#L3-L5),
  [kms_server.c:79–97](../../linux/third_party/gpu-screen-recorder/kms/server/kms_server.c#L79-L97),
  [kms_server.c:420–447](../../linux/third_party/gpu-screen-recorder/kms/server/kms_server.c#L420-L447),
  [kms_server.c:533–555](../../linux/third_party/gpu-screen-recorder/kms/server/kms_server.c#L533-L555)

## Install and launch

**HYPOTHESIS.** Persist the installed executable across recorder starts at
`/usr/lib/shadowless/gsr-kms-server`. Start a fresh helper as needed for a
capture session and close it with the recorder. Ship it in the signed native
package or a signed companion package for AppImage. An administrator authorizes
the package transaction once at install time. The package stages and validates
the bytes before granting exactly `cap_sys_admin+ep`. This is the narrowest
file grant evidenced by upstream for this path. It requires no set-ID bits or
other file capabilities. The native helper and its ELF interpreter and
dependencies come from root-controlled package paths. Prefer system libraries.
Any bundled libraries need equivalent ownership and authenticated package
provenance.

The desktop app, recorder, UI, settings, encoders and clip writers run as the
session user. Only the KMS helper needs the DRM operations behind the grant.
Keep that helper small and limited to the capture protocol. Before shipping an
executable callable by local users, validate that the helper itself enforces the
caller's active local seat and device eligibility. The helper should accept only
the required operations on verified DRM primary nodes for that seat and use a
private inherited Unix socket with validated requests and peer credentials.
Review its argument and environment handling, loader paths and privilege
lifetime. App-side checks alone cannot enforce policy on direct invocations.
This helper design needs a native privilege-boundary review.

The app passes its expected release to the managed recorder. The check lives at
the recorder's KMS launch site so the same opened executable reaches execution.

1. Start from a descriptor for `/` and walk the fixed canonical path. Open
   each directory relative to the preceding descriptor with no symlink
   traversal. Require UID 0, directory type and no group or other write access
   throughout the ancestry. Open the final file similarly. Require a regular
   ELF file with one link, UID 0 and exact mode `0755`. Apply equivalent trust
   requirements to the package-managed loader and dependency paths.
2. Inspect the opened inode's file capabilities. Require precisely
   `CAP_SYS_ADMIN` permitted, the effective flag set, and an empty inheritable
   set. Reject unexpected capability namespace metadata. Use the installed
   filesystem's actual capability metadata.
3. Hash the opened bytes with SHA-256. Require a match against the authenticated
   release manifest for the running app build, architecture and KMS protocol.
   The manifest binds the helper release/build identity to that digest, so the
   recorder can check the match without running the helper to query its version.
   Anchor manifest trust in package signatures or a trusted verifier and pinned
   signing key outside the user-writable AppImage. A writable adjacent manifest
   or digest supplied by the caller cannot authorize a payload.
4. Execute the verified ELF by descriptor, for example with Linux
   `execveat(fd, "", argv, envp, AT_EMPTY_PATH)`, using only the required
   descriptors and a controlled environment. If an update clears the opened
   inode's grant between verification and execution, the helper checks its
   effective capability at startup and exits before opening the device.
   Ignore user-controlled helper overrides on this path. A native check
   must confirm the kernel honors file capabilities with the chosen launch
   method, mount and sandbox policy.

**HYPOTHESIS.** Remove the per-start `pkexec` branch from the managed KMS path
and let portal capture start independently of the helper files. If KMS
verification or launch fails, offer the compositor's ScreenCast source when
available and report that direct monitor capture needs repair. Preserve the
saved source choice. The portal may request source selection. If neither route
is available, the dashboard and unrelated features still work. A fix will need
native launcher, package and managed GSR changes beyond this design.
The separate ScreenCast capture path exists today.
**CONFIRMED.** [capture_setup.c:371–395](../../linux/third_party/gpu-screen-recorder/src/recorder/capture_setup.c#L371-L395)

## Upgrade, rollback and removal

**HYPOTHESIS.** Use one administrator-authorized package transaction per
install, upgrade, explicit rollback or removal. Prefer a package that switches
app and helper together. When distributing the app separately, an installed
helper with a mismatched release becomes ineligible until the matching package
transaction completes.

1. Serialize installers with a root-only package lock. Verify signatures
   and a supported release sequence before staging. Standard upgrades must
   exceed the recorded high-water release. Apply the signed minimum allowed
   release on fresh installs and when evaluating a rollback. Store the previous
   authenticated release as inert rollback data in a root-only directory with
   neither execute permission nor a file capability.
2. Stage a new inode on the same filesystem in a root-only directory. Verify
   its bytes, set ownership and mode, and reapply the one file capability to
   this inode after all content and ownership changes. Verify the result and
   sync it before publication. Record the transaction in a durable root-owned
   journal before modifying the live install.
3. Under the package lock, clear the old inode's file capability,
   then atomically rename the new inode over the live name and sync the
   containing directory. This prevents a retained descriptor to the retired
   inode from acquiring the old grant after replacement. Clearing a file
   capability leaves already running processes unaffected. Allow ordinary
   sessions to finish or stop them explicitly when an update must revoke
   running code. On failure, recover from the journal and reverify the active
   inode before starting KMS. A missing grant during recovery takes the
   ScreenCast path if available.
4. A failed transaction can restore the previous trusted app/helper pair. An
   explicit rollback can publish only the recorded previous pair while the
   signed minimum permits it. Restage it on a fresh inode and reapply and
   verify the grant as above. Keep the high-water version so rollback cannot
   silently reopen the downgrade path. A release below the signed minimum is
   ineligible even for rollback.
5. For uninstall, stop any running KMS helper, remove the file capability from
   the installed inode, unlink the helper and remove its package-owned
   dependencies, manifest and recovery data. Preserve user preferences and
   clips. To restore direct KMS later, install an eligible signed package.
   Input overlay access and hotkey bindings have their own removal flows.

## Threats and fixtures

Production mitigations are **HYPOTHESIS**. Fixture tests exercise the
corresponding logic with a substitute owner UID and inert release data.

| Threat | Production mitigation | Fixture evidence |
| --- | --- | --- |
| Same-UID tampering | Put executable, trusted dependencies and install state under root control. Authenticate manifest independently of caller-owned files. | `test_same_uid_cannot_substitute_helper_and_rehash_manifest`, `test_wrong_owner_or_writable_ancestor_rejected` |
| TOCTOU between verification and execution | Walk via directory descriptors, hash and check capabilities on the opened inode, then execute that descriptor. Revoke the outgoing inode's grant and check effective capability at helper startup. | `test_toctou_keeps_the_verified_inode_open` replaces the name after verification, confirms the held descriptor still points to the original data, and rejects the new inode even though the bytes match. |
| Symlink substitution | Reject symlinks in the path and reject multiple links on the executable. Use descriptor-relative staging and publication. | `test_symlinked_helper_cannot_verify`, `test_symlinked_ancestor_cannot_redirect_install`, `test_hardlinked_helper_cannot_verify` |
| Downgrade | Require a strictly increasing upgrade sequence and a signed minimum. Allow explicit rollback only to an eligible recorded previous pair and retain the high-water mark. | `test_downgrade_blocked_even_after_explicit_rollback`, `test_rollback_requires_the_exact_previous_release` |
| Stale helper after app update | Require an exact match against the running app build's manifest before allowing KMS launch. Offer ScreenCast while the package is repaired. | `test_stale_helper_after_app_update_is_ineligible` |

A same-UID process can still tamper with a user-owned AppImage and control the
user's own app session. It cannot be the trust anchor for a privileged install.
Keep the installer and its signature verification in the trusted package path.

## Input overlay

**CONFIRMED.** Keep the existing one-shot `shadowless-input-setup` flow for
passive peripheral overlays. Use existing readability first. With explicit user
consent, the helper installs a per-vendor/product/class `uaccess` udev rule.
Logind applies its ACL to matching devices for the active seat. Shadowless reads
the events as the session user. Never add the user to the `input` group.
The user can remove the rule and the helper attempts to clean eligible ACLs.
Other processes under the same UID share the access and the ACL can allow
writes, even though Shadowless opens event devices read-only. Distro packaging
can use the existing path-specific Polkit action for the root-owned input
setup helper. KMS install and removal have no role in this flow.
[LINUX_INPUT_ACCESS.md:21–50](../LINUX_INPUT_ACCESS.md#L21-L50),
[LINUX_INPUT_ACCESS.md:63–73](../LINUX_INPUT_ACCESS.md#L63-L73),
[LINUX_INPUT_ACCESS.md:115–119](../LINUX_INPUT_ACCESS.md#L115-L119),
[input_setup/main.cpp:235–259](../../linux/helper/input_setup/main.cpp#L235-L259),
[input-access.policy:4–18](../../linux/packaging/polkit/io.github.zefth051.shadowless.input-access.policy#L4-L18)

## Hotkeys

**CONFIRMED.** Shadowless uses the session D-Bus XDG `GlobalShortcuts` portal
to create a session, bind named shortcuts and receive `Activated` events.
Hyprland additionally uses compositor bindings on successful portal setup.
Hotkeys need no raw keyboard access, evdev ACL or administrator grant.
Desktop approval and persistence depend on the portal backend. If the
desktop cannot register a shortcut, keep controls available in the dashboard
and tray.
[shortcuts.cpp:100–169](../../linux/platform/hyprland/shortcuts.cpp#L100-L169),
[shortcuts.cpp:181–242](../../linux/platform/hyprland/shortcuts.cpp#L181-L242),
[LINUX_PERMISSIONS.md:44](research/LINUX_PERMISSIONS.md#L44)

## Fixture and live validation boundary

Run `python3 -I -m unittest discover -s prototypes/perms` on Linux as a
regular user. To use the CLI, pass an existing, dedicated mode-`0700` directory
created with `tempfile.TemporaryDirectory(dir="/tmp")` as `--root DIR`.
`install VERSION` and `upgrade VERSION` stage synthetic helper text,
`verify VERSION` uses the supplied app version, `rollback VERSION` requires
the recorded previous version, and `uninstall` removes managed release data.
Versions are positive integers. `--owner-uid` substitutes for the expected
root UID and defaults to the current effective UID.

The simulator binds a JSON capability record to the fixture inode, derives the
trusted digest independently of the on-disk manifest, and switches activation
by atomically replacing one state record. Only the active release can verify.
Retained releases and their sidecars are inert records. Uninstall removes the
fixture's state, including its high-water mark. Production also uses a signed
minimum across fresh installs. The test UID can edit its own fixture tree, so
the tests model the ownership policy and name-replacement behavior without
simulating kernel capability enforcement, signature verification or the
installer's power-loss journal.

**Real administrator steps, NOT executed** in this worktree

- Install, replace or remove any package-managed helper, trusted metadata,
  dependency, lock or journal in the system install directories, including
  creating or changing root-owned paths and their modes.
- Apply, clear or reapply the real capability during install, upgrade, rollback
  or uninstall. Reading existing metadata for launch verification runs as the
  session user.
- Install or remove the separate input policy or udev rule, reload or trigger
  udev, or remove device ACLs.

**HYPOTHESIS.** Live acceptance is pending on Arch Linux and CachyOS with
Hyprland and Plasma. Check file capability execution and DRM access, repeated
KMS starts without Polkit, update recovery, uninstall and ScreenCast fallback
with the designated displays and GPUs. Windows 10 and Windows 11 use the
Windows capture path and this Linux helper does not apply there.
[Compatibility targets](../COMPATIBILITY.md#priority-systems-current)
