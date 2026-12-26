# Export sync and publication

## Fast cut timeline

FFmpeg's input `-ss` seeks to the preceding keyframe. With accurate seeking,
decoded audio discards the packets before the requested start, while copied
video can retain that preroll. An output `-t` also clips chapters against the
requested duration even when the copied video timeline includes preroll.

Fast exports with audio encoding or filtering first copy the video and audio
packets into a leased temporary file in the source container. Input `-ss` and
`-t` establish the packet interval. The second command reads the whole
interval without seeking again, keeps the intermediate timestamps with
`-copyts`, and suppresses a second timestamp shift from encoder priming.
Untouched streams can still be copied. This path requires temporary space for
the packet cut as well as the export. Replace preflight reserves up to one
source file's worth of extra space for that cut.

For chapters in the requested range, the first source video packet and first
copied video packet establish the chapter offset. The source seek accounts for
the demuxer's start time. Embedded chapters and a live marker journal use the
same rebasing. An export that can copy all requested packets still uses a
single output pass, with a short origin probe when chapters are present.
When the video uses accurate seeking, audio is decoded on the same cut
timeline. Audio mixing and layout rules are in [the audio export contract](AUDIO_EXPORT_CONTRACT.md).

### Measured on Linux with FFmpeg n9.1

`crates/media/tests/export_sync.rs` generates 25 fps H.264 at GOP 250 and two
independent AAC audio streams. It detects decoded white flashes and tone
onsets on the same output PTS clock. It tests a 4–6 s trim in MP4 and MKV,
both with ordinary timestamps and with a 7 s timestamp offset, plus a
14–16 s MP4 trim from the next GOP. Every case covers independent tracks
with gain and limiter, legacy merge, Grouped, and Single mix.

On base revision `14aec28`, the first flash was at 1.280 s and its preroll
beep was absent. The first surviving beep was at 4.880–4.885 s, a first-event
mismatch of 3.600–3.605 s. The chapter appeared at 1.400 s instead of about
5.480 s in the first GOP, and was absent in all four modes of the second-GOP
case. With the shared cut, the maximum measured flash-to-beep error was
0.063 ms across the matrix. Both beeps survived and all chapters stayed within
one 40 ms video frame of their expected position.

## Replace and Restore publication

The Recovery Store holds its existing transaction lock throughout staging and
publication. After flushing the staged clip, it saves the identity of that
file and the intended target in the journal. It then prepares the old bytes
as a hard link when supported, or a flushed copy when the store is on a
different volume or the link is unavailable. It publishes that backup in the
store, syncs the directory where supported, and records the backup identity in
the journal. The original pathname is available throughout these steps.

The commit point is a single same-directory rename over the original.
Linux uses rename-over-target and needs no `RENAME_EXCHANGE` support. Windows
uses `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` and
`MOVEFILE_WRITE_THROUGH`. The cross-volume copy flag is excluded from the
commit operation. A missing Restore target uses a no-clobber rename.
Windows has no directory flush in this implementation, and crash durability
depends on the filesystem and storage device. A Windows sharing violation
can prevent replacement. Linux filesystem crash guarantees and Windows
runtime behavior are separate from the process-interruption tests.
[Microsoft MoveFileExW reference](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)

Recovery recognizes the committed target by its staged identity. It finishes
the index update and consumes a restored version only after publication.
Before the commit, recovery keeps the original and discards incomplete
staging. If the target name is missing and a verified durable backup exists,
recovery republishes those bytes without clobbering any newly occupied name.
Existing journals that moved the original away before publication still use
their previous rollback rules. The lock coordinates Core writers. Files
modified by other programs are checked by identity, size, and modification
time at transaction boundaries.

Linux tests interrupt Replace and Restore after stage flush, journal save,
backup preparation, backup rename, durable backup, and target replacement.
Additional cases exercise recovery after consuming a restored version,
repair of a missing target, legacy journal replay, cross-volume publication,
and byte equality. The Windows MSVC target is compile-checked. Windows 10/11
runtime and power-loss behavior remain unverified.
