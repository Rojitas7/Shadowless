# Recording markers as container chapters

Container chapters are the portable record of a completed Shadowless recording's
markers. A sibling `<recording>.markers.json` is an append-only JSONL journal
used while capturing and during recovery. Core also reads the older version-1
JSON envelope. A complete row is `{"t":2.137,"label":"Highlight"}`, measured in
seconds. Core flushes each append with `sync_data` and syncs the journal's
directory on Unix when creating it. Recovery skips a torn row.

## Container decisions and evidence

| Container | Decision | Evidence |
| --- | --- | --- |
| Matroska | Prefer `mkvpropedit --chapters <xml>` on a same-directory Linux copy-on-write clone when available. The tool edits that inode in place without copying the video payload. If the tool or reflink is unavailable, use the FFmpeg remux. | From docs, mkvpropedit directly modifies a Matroska file and accepts chapter XML. Direct edits to the original cannot guarantee byte-identical failure, so Shadowless edits a clone. The native tool path needs a live mkvpropedit test. The FFmpeg path is verified on synthetic MKV with three audio tracks. Blackmagic's Resolve 18.5 guide documents MKV chapters as media markers. Resolve import untested. [mkvpropedit manual](https://mkvtoolnix.download/doc/mkvpropedit.html) · [Resolve 18.5 guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=59) |
| MP4 | Stream copy all media tracks and map chapters from a second `-f ffmetadata` input. Keep FFmpeg's default QuickTime text chapter track and Nero `chpl` atom. Count the added chapter track separately from the original media streams. When replacing prior chapters, identify the old track by the movie's `tref/chap` reference. | From docs, FFmpeg ordinarily writes both representations and `disable_chpl` suppresses the Nero atom. Apple specifies the text track and reference for QuickTime. OBS documents Resolve reading its MP4/MOV chapters. This gives a reason to keep the QuickTime track. It does not establish which representations Resolve reads in FFmpeg output, including a `chpl`-only file. Synthetic FFmpeg round-trips are verified. Resolve and QuickTime Player imports are untested. [FFmpeg formats](https://ffmpeg.org/ffmpeg-formats.html#mov_002c-mp4_002c-ismv) · [Apple chapter lists](https://developer.apple.com/documentation/quicktime-file-format/chapter_lists) · [OBS Hybrid MP4 and MOV](https://obsproject.com/kb/hybrid-mp4) |
| MOV | Use FFmpeg's MOV muxer with the same chapter input. Read imported MOV chapters through ffprobe. | Synthetic H.264/AAC MOV round-trip verified. NLE import untested. [FFmpeg formats](https://ffmpeg.org/ffmpeg-formats.html#mov_002c-mp4_002c-ismv) · [Apple chapter lists](https://developer.apple.com/documentation/quicktime-file-format/chapter_lists) |

FFmpeg 9.1 tests showed its QuickTime chapter track starts at zero and stretches
samples over gaps. Shadowless emits padding entries when needed so a later first
marker and chapter bounds survive. Core omits those entries from marker listings
and secondary exports using a container metadata tag that identifies the
padding indices. Container readers may show the padding entries.
Chapter timestamps use `TIMEBASE=1/1000`. Unlabeled markers acquire a numbered
title on finalization. QuickTime requires positive-length samples, so markers
which round to the same millisecond can move by a tick to remain distinct.
Times beyond the finalized duration are bounded to the end of the file.

The remux uses `-map 0 -map_metadata 0 -c copy`, with per-stream metadata
mapping by FFmpeg and an explicit chapter source. It preserves muxer-supported
global and track metadata. Container-specific private boxes, file layout and
muxer-generated fields can change when FFmpeg regenerates the container.
Before a remux, Core requires the recording's size plus 64 MiB available on the
destination filesystem. FFprobe verifies ordered stream count and codecs,
stream dispositions, supported tags, start time, duration and chapter starts,
ends and titles. The start and duration
checks allow one Matroska timestamp tick and probe rounding. The worker flushes
the same-directory candidate and publishes it using the existing media export
replacement helper. A tool, probe, space, or replacement failure retains the
recording and journal. A successfully embedded set is recognized on retry
without rewriting the video. Recovery preserves an existing, different chapter
set and keeps the journal for inspection. No recstore API is present in this
worktree.

## Capture and recovery

- **GSR source inspection.** Core advertises MKV and MP4 and defaults to MP4.
  The bundled muxer asks libavformat for `+hybrid_fragmented` when built with
  libavformat at least 62.6.101 and when the flag exists. FFmpeg's hybrid mode
  writes fragmented media while recording and converts to regular MP4 at
  successful close. On older builds the GSR path does not request this flag.
  MKV uses the Matroska muxer. GSR uses separate recording destinations and
  replay packet storage. Source for this build is
  `linux/third_party/gpu-screen-recorder/src/recorder/muxer.c` and
  `crates/gsr-adapter/src/capture.rs`. Real GSR container output with this
  chapter code was untested. [FFmpeg hybrid fragmentation](https://ffmpeg.org/ffmpeg-formats.html#mov_002c-mp4_002c-ismv)
- **OBS from docs.** OBS's own Hybrid MP4 output accepts in-recording chapter
  requests through a hotkey, WebSocket, or the OBS frontend API
  (`obs_frontend_recording_add_chapter`). Hybrid MOV supports the same feature.
  This API targets the OBS hybrid output and gives no generic libobs muxer
  guarantee.
  OBS serializes those chapters at finalization, and its docs say they cannot
  be recovered after an OBS crash. GSR's FFmpeg hybrid fragmentation mode
  exposes no supported way to embed chapters safely while GSR is writing.
  The journal therefore carries the marker data until recording ends.
  The current Core EngineHost supports replay only on Windows. Observed OBS
  timing, recovery and import were untested here. [OBS Hybrid MP4 and MOV](https://obsproject.com/kb/hybrid-mp4) · [OBS implementation notes](https://obsproject.com/blog/obs-studio-hybrid-mp4)
- **GSR timing from source.** The bundled position query samples the recorder's
  pause-adjusted media clock with microsecond precision. Standalone recording
  uses its clock origin. In a combined session, GSR subtracts the first
  accepted video packet's PTS for the attached recording, reporting zero
  before that origin is known. No additional fixed encoder-latency adjustment
  is applied. Marker timing against a real capture is untested. The Core mock
  pause exclusion and FFmpeg chapter readback are verified with a 59.94 fps
  synthetic file. Other remux tests use 29.97 fps.
- **Core behavior verified by tests.** With replay alone or no capture, the
  marker command returns `NotRecording` and creates no files. While paused it
  returns `Recording paused`. When both outputs run, a marker belongs to the
  full recording. `clip+marker` saves the replay clip normally and journals the
  marker on the recording. `marker` saves only the marker during recording.
  `clip` requests the ordinary replay save. Replay clips and exports of
  ordinary replay clips have no recording chapters.
- **Finalization verified by tests.** The recording save or stop queues work
  on a background worker. On Core start the worker scans the configured
  library, the default library if different, and immediate game folders for
  journals with an adjacent media file. The worker skips journals owned by
  active recordings. A Core shutdown cancels in-flight jobs and recovery
  retries any pending journals on the next launch. The same verification applies
  during recovery. An unreadable recording still needs media repair and retains its
  journal. This applies to an interrupted MP4 with no readable movie metadata.
  A real abrupt hardware capture failure was untested.
- **Editing verified by tests.** Core reads container chapters through
  `ffprobe -show_chapters` for imported or finalized files. Trim keeps chapter
  starts in the inclusive requested interval, shifts them by the requested
  start, and clips their ends. Merge adds the verified duration of each
  preceding input to subsequent chapter times. Fast trim retains its existing
  keyframe seek behavior and may retain frames preceding a non-keyframe cut.
  Marker time is on the requested edit interval. Use precise trim when the
  first visible frame must match the requested cut.

On Arch Linux and CachyOS, recording markers require the bundled GSR position
request. On Windows 10 and 11, the shared editor can read, carry, and export
existing chapters with FFmpeg and FFprobe. The current Windows Core backend
does not create recording journals. In any platform, missing chapter tools
leave capture running and preserve journals for a later retry.

## Secondary marker formats

Media markers belong to a source recording. Timeline markers belong to a
sequence position, which changes when a source is trimmed or moved on the
sequence. Container chapters carry source time. The client contract for
secondary exports is in [Core editor API](CORE_EDITOR_API.md).

| Format | Marker scope and status |
| --- | --- |
| JSON and CSV | Implemented. Time in seconds on the source file. Format valid in tests, editor import untested. |
| EDL | Implemented as marker events with one video frame of duration, non-drop frame numbering, zero timeline origin, and `C/M/D` marker comments. Fractional input uses the rational average video frame rate to choose the frame before formatting its nominal timecode. Timeline marker interchange. Format valid in tests, import untested. [Resolve EDL marker report](https://ltbits.github.io/davinci-resolve-manuals/DR14/DR14-RM-09.pdf#page=60) · [Marker comment example](https://github.com/shellshape/chapterize) |
| Premiere XMP and XML | Premiere documents XMP source clip markers and sequence markers within the project workflow. Legacy Final Cut Pro XML interchange can represent clip and sequence data. A dedicated writer for either needs a validated Premiere import fixture. [Adobe export metadata](https://helpx.adobe.com/uk/premiere/desktop/render-and-export/export-files/overview-of-export-settings.html) · [Adobe XML import](https://helpx.adobe.com/pdf/cs6/premiere_pro_reference.pdf#page=118) |
| FCPXML | Apple defines frame-duration markers on clip elements and sequence content. Clip time and timeline time need explicit placement and frame-rate conversion. Exporter and import untested. [Apple marker schema](https://developer.apple.com/documentation/professional-video-applications/associating-ratings-keywords-markers-and-metadata-with-media) |
| Kdenlive | Project-bin clip markers and sequence timeline markers have separate scopes. Kdenlive documents native JSON reimport for marker data and OTIO conversion. Shadowless JSON is its own schema. Kdenlive export and import untested here. [Kdenlive markers](https://docs.kdenlive.org/en/cutting_and_assembling/markers.html) · [Kdenlive OTIO import](https://docs.kdenlive.org/en/user_interface/menu/file_menu.html#opentimelineio-import) |
| OTIO | Put a source-relative marker on a clip instance and a sequence-relative marker on the timeline stack when targeting Kdenlive's documented conversion. Editor adapters choose whether to preserve those markers. Exporter and import untested. [OTIO serialized data](https://opentimelineio.readthedocs.io/en/latest/tutorials/otio-serialized-schema.html) · [Kdenlive OTIO import](https://docs.kdenlive.org/en/user_interface/menu/file_menu.html#opentimelineio-import) |

The MKV and MP4 demos each contain four named chapters, H.264 video, and
three AAC tracks. The companion README lists expected source times. The demos
are for media-marker import checks with a real Resolve installation.
