# Core recovery store

Save as new publishes a sibling clip. Replace Original runs the same exporter and
keeps a recovery version of the previous file. Core's gallery and editor use the
same clips root and recovery commands. Gallery `delete <name>` still routes an
ordinary clip to the desktop Trash where that feature is supported.

## Publication and restore

Before FFmpeg starts, Replace Original estimates output space and checks usable
bytes on the volume holding the staged output. The estimate allows for stream
copy preroll, encoding, and index updates. A different store volume must also
have room for the whole original and the index. Core reports the failing
volume's requirement as `err insufficient-space needed=<bytes> available=<bytes>`.
The media API returns `MediaError::InsufficientSpace { needed, available }`.
The client returns an `io::Error` with a downcastable `InsufficientSpace` payload.
Estimates cannot reserve disk space against other writers. A write that runs
out of space later fails through the normal rollback path.

FFmpeg writes into a hidden stage beside the target and must exit successfully.
FFprobe checks the result's positive duration, plausible trim length, one
video stream with valid dimensions, and the requested number of audio tracks.
An MP4 chapter data stream is allowed. Fast trims can include keyframe preroll.
The stage is flushed before the store displaces the original. A local rename
preserves the original file's byte content, streams, chapters, and embedded
metadata without copying it. For a different filesystem, a cancellable copy is
flushed on the store volume before the old clip is set aside by a local rename.
A final no-clobber rename publishes the verified video at its original path.
Cancellation before that rename rolls back. Once publication commits, journal
finalization can be retried without running FFmpeg again.

Restore publishes the selected version at its original path and consumes that
entry. A current clip at the same path is saved as a new version with reason
`restore`. Same-filesystem restore stages a hard link and removes the indexed
name after publication. Filesystems without hard-link support can use a checked
copy. Restore recreates an original clip's missing folders under the clips root.
`--as-copy` flushes an independent file and leaves the recovery entry available.
A relative copy path is under the clips root. An absolute path explicitly
selects another directory. Copy destinations must have an existing parent and a
vacant filename, and must be outside the recovery store.

## On-disk format

The default directory is `<clips root>/.shadowless-recovery/`. Core can use an
existing alternate base directory with `SHADOWLESS_RECOVERY_DIR`. Each clips
root gets its own store in that base directory. The store holds a filesystem
lock during journal repair, replacement, restore, and retention changes. A
concurrent request can retry when the store is busy.

`index.json` is versioned JSON. Version 1 contains the clips root, an `entries`
array, and one `pending` transaction or `null`. Index writes use a new sibling
file, flush it, and atomically rename it into place. Each version has one data
file named `<version_id>.clip`. Its entry includes `version_id`, `original_path`,
`original_name`, `replaced_at` (Unix seconds), `size` (bytes), `expires_at`
(Unix seconds or null), `replaced_by`, and `reason` (`replace` or `restore`).
`session_id` and `boot_id` are present for the corresponding retention policies.
When restore keeps a displaced clip, that version has its own ID and retention.

Pending records identify the target, the stage, the original and stage file
identities, the optional backup, and the optional consumed version. Operation
paths derive from the pending ID under the validated store or target parent.
The index validates version IDs before constructing file paths. Retention
deletes indexed data inside the store using canonical path checks and rejects
symlinks and junctions. Journal repair can remove the transaction's own
identified staging files beside the target.

| Interruption point | Next startup or store access |
|---|---|
| Journal recorded, output absent or only partially written | Discard the stage and clear the journal. The original is still at the target. |
| Stage flushed, original still in place | Discard the stage and any uncommitted store copy. |
| Local original displaced, target empty | Move the original back, discard the stage, and clear the journal. |
| Verified stage renamed into target, index commit pending | Match the staged file identity at the target, keep the backup, finish consuming a restored version if applicable, and clear the journal. |
| Expired data unlinked, index rewrite pending | Drop missing entries on the next sweep. |
| An unrelated writer takes the target while an operation is in progress | Preserve the writer's file and retain recoverable original data. An ambiguous transaction stays journaled. |

## Retention and IPC

Core stores `recovery_retention` with other settings. It defaults to `24h`.
Changing it affects future versions. The timestamp-based options are `24h`,
`3d`, and `7d`. `manual` keeps versions until explicitly deleted or restored.
`session` retains versions for the creating Core session. `boot` retains them
for the current OS boot. Both are explicit settings. Session markers are held
by the creating Core, so a second live Core sharing the store preserves them. If a recorded boot
identity cannot be compared, Core keeps the version.

Expiry uses the recorded time or identity, including time elapsed while Core
was closed. Core sweeps the active store on startup and on store access. A
graceful shutdown also sweeps session versions. Disk space is reclaimed on a
sweep, so a closed machine needs no background process. Low space never evicts
unexpired versions.

| Control command | Reply |
|---|---|
| `recovery list [offset]` | `recovery {"entries":[...],"next":null}` or a numeric next offset |
| `recovery restore <version_id> [--as-copy <escaped-path>]` | `ok` |
| `recovery delete <version_id>` | `ok` |
| `recovery usage` | `recovery {"bytes":N,"count":N}` |
| `recovery empty confirm=EMPTY` | `ok`. The exact confirmation token is required. |
| `recovery sweep` | `recovery N` with the number of removed entries |
| `set recovery_retention <policy>` | `ok` |

Control subscribers receive `event recovery-changed` when recovery data changes.
Restores and copies that publish a clip also send `event library-changed`.
The client recognizes the recovery event via
`CoreEvent::is_recovery_changed()`, preserving exhaustive matches on the
existing enum. The media protocol also emits its usual trim events.

## Platforms and evidence

- **Linux (Arch and CachyOS targets).** Free-space checks use `statvfs`. Mount
  IDs and device IDs identify cross-filesystem paths. Local no-clobber renames
  use `renameat2`. File and directory changes are flushed with `fsync`.
  Boot retention uses `/proc/sys/kernel/random/boot_id`.
- **Windows 10 and 11 targets.** Free-space checks use `GetDiskFreeSpaceExW`.
  Volume serials identify local paths. The store directory is hidden and
  publication uses write-through `MoveFileExW`; staged data and the index are
  flushed before rename. Windows has no portable directory fsync in this
  backend. Boot retention uses the boot environment GUID returned by
  `NtQuerySystemInformation`. See
  [MoveFileExW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)
  and the [boot environment structure](https://ntdoc.m417z.com/system_boot_environment_information).
- Linux validation uses offline Rust tests, synthetic FFmpeg MP4s, Unix stream
  pairs for Core IPC, and simulated journal interruptions. The cross-device
  fixture uses Btrfs and tmpfs when available. Native Windows file operations,
  sharing violations, boot behavior, and real power-cut recovery require
  runtime validation. Windows cross-target type checking covers the Rust code.
