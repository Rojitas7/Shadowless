# Core audio spool and recovery

The Linux GSR integration uses the spool and manifest from
[AUDIO_PARITY_PLAN.md](AUDIO_PARITY_PLAN.md). Core owns the session directory
and its journal. The engine owns the manifest and audio files within each
recording's subdirectory.

## Capture lifecycle and on-disk format

```text
<clips root>/
  .shadowless-spool/
    roots.json                 # default clips root only, when an override is recorded
    <32 lowercase hex digits>/
      session.json
      shadowless-audio-XXXXXX/
        manifest.json
        commit.json            # durable engine builds
        0.mkv
        ...
```

Core opens every directory component without following symlinks. The spool
root, session and engine subdirectories must be owned by Core's user, have
mode 0700, and be on the clips root's device. Core creates the spool root in
the selected clips directory. A mount at the spool path that prevents this
placement is an error. A directory lock excludes recovery while the engine or
its finalize worker may still write. The managed engine's parent-death binding
covers crashes of the owning Core.

Core opens one private session per resolved dynamic GSR launch. Continuous,
simultaneous and replay-only launches use the same lifecycle. Static capture
opens no spool. Each retry gets a fresh directory on the clips volume. The
adapter passes the directory through `SHADOWLESS_AUDIO_SPOOL_DIR`. Core holds
the lease through recorder exit and verification. Replay-only sessions
normally have an empty spool because their replay buffers live in RAM.

| State | When Core records it |
| --- | --- |
| `launching` | Before the recorder starts, with mode and probed contract pin. |
| `capturing` | The recorder is ready. Core takes the base path from the manifest when available, including when a recording starts beside replay. |
| `stopping` | Core begins STOP or stops a recording beside replay. |
| `finalizing` | The adapter receives the engine's progress event, or Core begins checking the output after STOP. |
| `done` | The engine stopped successfully and Core verified every remaining recording spool. Empty replay-only sessions can finish on a clean STOP. |
| `failed` | Launch or STOP failed, the engine exited unexpectedly, or Core could not verify the output. |

A successful `record off` can verify and remove that recording's stem
directory while replay continues under the same lease. A crash releases
the failed lease after the recorder has stopped, so recovery can run
alongside a new capture attempt.

`session.json` is versioned UTF-8 JSON. Core writes a new 0600 sibling file,
flushes it, atomically renames it, and flushes the directory.

| Field | Version 1 |
| --- | --- |
| `version`, `id` | `1` and the session directory name |
| `state` | `launching`, `capturing`, `stopping`, `finalizing`, `done`, or `failed` |
| `engine_pin` | Probed contract identifier, such as `gsr-contract-v1`, initially null |
| `mode` | `replay`, `recording`, `recording-with-replay`, or initially null |
| `base` | Absolute file path beneath the clips root or null |
| `media_failure` | Optional diagnostic from a failed media validation. |
| `dismissed` | Optional boolean that hides the orphan from discovery. |
| `engine_cleanup` | Retry inventory with the base path and output stamp. A retry rechecks the engine commit, manifest and media before using the inventory. |
| `publish` | Absent until staging is verified. Contains the original and staged file stamps, the source inventory (session ID, engine name and directory identity, and manifest/stem stamps), and its Recovery Store transaction proof. |

File identities are arrays of device, inode, byte length, mtime seconds and
mtime nanoseconds. Core reserves `done` for a verified publish. `failed`
keeps the records needed for retry, including any existing publish receipt.

Manifest v1 records `version`, `base`, `origin_us` and the `stems` array.
Each stem gives its `index`, `file`, `name`, `kind`, `app`, `game`,
`stream_index` and `first_audio_frame_us`. Core ignores unknown fields and
accepts absent optional fields from older engines. The journal can supply a
missing base path. Continuous mode can supply a missing zero origin. If the
first-frame timestamp is absent, the Matroska stream's start PTS supplies the
capture-clock time. An unknown manifest major version, conflicting base paths,
missing simultaneous-recording origin, malformed stem list or missing stem
file leaves the source data in place. More than one outstanding engine
directory under a session requires review before recovery.

## Finalization and restart

The normal recording stop requires a successful recorder STOP and a
matching `shadowless-audio-finalized` report. Core probes the published
file for video, positive duration, a stream count matching the engine
report, and a contiguous suffix of audio streams with the manifest's
indices and titles. The first stem stream index gives the number of base
streams. Core snapshots the manifest for audio layout tagging and checks
file identities before removing the matched manifest and stems. The probe
and cleanup leave the recording file in place. A rejected STOP, missing
report, or unreadable or mismatched output keeps the source data for recovery.
Core syncs the verified output and its parent, then journals a cleanup
retry inventory before unlinking any source.

For the current engine, Core accepts a v1 `committed` record when the base
path names the recorded stage device and inode, the stage sibling is absent,
and manifest base identity and end time agree wherever supplied. The same
validation applies to a future `cleaned` record that retains the v1 fields.
A successful live STOP may also have no commit file, including older engines
and the planned state where the engine removes its commit before reporting
success. After restart, an engine receipt alone supplies no deletion
authority. Core requires the durable commit and manifest, probes the current
output again, and matches the surviving inputs against any recorded retry
inventory. It removes the data files before the commit and manifest.
`writing`, `prepared`, an `incomplete` marker, inconsistent identities,
and unexpected files are retained for inspection. A crash in the final
metadata-removal steps can leave a small residue for manual review.

Startup and post-stop discovery inspect the saved inputs. Busy sessions and
sessions leased by another scan are skipped immediately. The worker can open
and retry an orphan by ID. The default clips root anchors the output history
in `.shadowless-spool/roots.json`. Core records absolute output roots and
directory identities there. It skips unavailable or replaced history roots.
If `roots.json` is unreadable, Core logs the error and includes a warning in
the spool list. The current root and roots already known to this process
remain available.
Lookup uses the selected orphan's own clips root and Recovery Store. An ID
present in multiple roots is ambiguous and recovery or dismissal is refused.

The Recovery Store preflights both the output and backup volumes before
FFmpeg starts. The stage estimate is the total base and stem size plus the
store's five-percent margin and 1 MiB of muxing headroom. FFmpeg stream-copies
the base tracks, metadata and chapters and appends stems by manifest index.
The stem start is `first_audio_frame_us - origin_us` relative to the base
timeline. Out-of-window stem packets are dropped at the packet boundary.
Surviving stem packets retain their bytes. FFprobe checks readability,
video presence, duration within 100 ms, stream counts, chapter preservation,
and appended stream titles and starts. External marker journals stay at
their original sidecar path. A supplied full layout replaces the
`shadowless_audio_layout` tag. With no supplied layout the now-stale tag is
removed and the track titles describe the physical streams.

Core retains the directory and regular-file descriptors used for parsing,
probing and remuxing. FFmpeg and FFprobe receive descriptor paths with the
known container format. The Recovery Store writes to a private sibling
directory and preserves the held original as a recovery version before
exchanging the stage with the target. The exchange retains the displaced
entry for identity checking. A mismatch preserves both entries for review.
Linux recovery replacement requires atomic `RENAME_EXCHANGE` support.
If the drive rejects it as unsupported, Core can show “This drive does not
support safe recovery replacement”. The recording and spool remain available.
Core flushes the spool receipt before exchange. After commit the Recovery
Store checks the transaction proof, target, original backup and their
final inode change times while holding the store lock through cleanup. Cancellation before
commit keeps the original and spool payload. The worker uses the ordinary
Core cancellation token, including on shutdown. Cancellation after commit
still leaves the same resumable receipt.

| State found after restart | Recovery |
| --- | --- |
| Empty session or a manifest explicitly listing no stems, with no other engine data | `nothing-to-recover`. The scan leaves it in place. |
| Base and declared stems present, with usable manifest fields | `recoverable`. The inputs still have to pass the worker's media checks. |
| Verified stage recorded but the Recovery Store rolled back | The original identity still matches. Remux may be retried. |
| Pre-upgrade publish receipt with the original, manifest, and stems still matching their recorded stamps | Retry remux and issue a new proof. If those inputs changed or the old stage already replaced the original, retain the spool for review. |
| The target and backup match a committed Recovery Store proof for this inventory | Let the store repair any interrupted commit. Mark the session done and finish cleanup without starting FFmpeg again. |
| Missing or ambiguous inputs, unexpected files, changed target, invalid journal, or failed media validation | `unrecoverable-keep`. Preserve the data for inspection. |

A journal-only or legacy stage receipt cannot authorize deletion. A committed
spool version is pinned while Core's spool session directory remains. Once
cleanup removes the session directory, the configured retention applies.
If an earlier version already expired the backup, the spool remains for review.
Engine cleanup records a final phase after all verified stems are removed.
A restart can then validate and remove the remaining metadata even if
`commit.json` was already removed. Cleanup moves
each verified entry into a private same-volume quarantine and checks the
moved entry against the held descriptor and expected stamp before unlinking
it. A mismatched move restores the name if free or retains the moved entry in
quarantine. The Recovery Store saves each quarantine move's identities before
renaming and replays interrupted moves before checking the staging directory.
It journals the identity of an empty backup copy before writing so rollback
can remove the verified partial copy. If the recording is missing or has
changed externally, the store logs the conflict and defers the transaction
with its files intact. History and restore remain available for other clips.
Core uses nonrecursive directory removal. The owner-private spool
and Recovery Store are the trust boundary. Another process with the same UID
can rewrite both journals or change private directory entries. A suspected already-muxed
engine output is refused when its last audio tracks match the manifest
titles or the media stream count differs from the manifest's unmuxed base
count. Core's publish receipts let it resume a verified cleanup.
Matroska stems and some crash-open recordings remain readable, depending on
what reached disk. An unflushed or unreadable base cannot be recreated from
audio files. RAM replay buffers are outside this recovery path.

## Space estimate

Before launching dynamic recording or starting a recording beside replay, Core checks
user-available bytes on the clips volume with `statvfs`. It budgets one
minute at the greater of 100 Mb/s and the requested video bitrate, plus
66 audio streams at 512 kb/s each. It doubles the estimate for the remux
copy and adds 64 MiB of headroom. Automatic video bitrate uses the 100 Mb/s
estimate. Capture can continue after a low-space warning. Long or high-bitrate
sessions can use more space.

The GSR spool applies to the Linux backend on Arch Linux and CachyOS.
Windows 10 and 11 continue to use the Windows capture backend and its
existing Recovery Store paths.

## Control IPC

These Linux verbs use the existing recovery worker and the current and journaled clips roots.

| Command | Reply |
| --- | --- |
| `recovery spool-list [offset]` | `recovery {"sessions":[{"id":"…","class":"recoverable","detail":null}],"next":null}`, with a numeric continuation when paged and a `warning` if the root history is unreadable |
| `recovery spool-recover <session-id>` | `ok` after verified publish, or `err …` with the reason the sources were retained |
| `recovery spool-dismiss <session-id>` | `ok` after hiding the orphan, or `err …`. Dismissal keeps the recording, stems and journal. |

Core emits `event recovery-changed` for orphan candidates and when publication
changes the Recovery Store. Dismissal uses the same notification. Subscribing
clients also receive the recovery notification after the subscription
acknowledgement when candidates are already present. Successful recovery
emits `event library-changed`. Start at offset 0 and pass back `next` as
returned. Continuations use an in-memory snapshot so changes to another
session do not shift the remaining pages. Refresh after an expired cursor.
Explicit legacy offsets still start from the live list. Existing Recovery
Store verbs keep their response formats and semantics.

| Event | User-visible meaning |
| --- | --- |
| `event finalization-progress`, `event audio-finalizing` | The recorder is finishing its audio tracks. |
| `event audio-finalized <json>` | The recorder reports its output path and stream count. Core still checks the result. |
| `event audio-finalization-failed <json>` | Core kept the recording and audio data after STOP or verification failed. The stop command can also return an error. |
| `event capture-health <json>` with kind `audio-spool-space` | The clips drive has less space than the initial estimate, or available space could not be measured. The overlay asks the user to free up space. |


## Integration requests

- In `ipc/capture.rs`, call `Core::journal_spool_output_root()` after assigning
  a validated effective clips root and before creating the first spool in that
  root. Keep the default clips root fixed as the journal anchor. Startup
  already calls the same entry point. Repeated calls verify the recorded
  directory identity without taking the writer lock or rewriting the journal.
  Handle the returned error as a recovery diagnostic. The current root stays
  known to this Core process, and a later call checks the journal again.
- In the read-only `ipc/core.rs` lifecycle fixture, change
  `durable_engine_commit_is_retained_when_core_cannot_verify_cleanup` to
  expect a successful stop and removed spool. Its current fake commit
  matches the published file. Use a mismatched stage inode or unexpected
  spool file for a separate retention test.
- For stronger independent crash provenance, the engine can publish the
  final output size and timestamps and per-stem file identities in its
  durable commit. The current v1 engine schema supplies device and inode for
  the original and stage. Core verifies retained files and validates the
  output against the declared streams under that contract.
