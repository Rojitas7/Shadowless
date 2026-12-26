//! Stream-copy finalization of a stopped recording and its detached audio stems.
use crate::{
    audio_layout, input_options, process, recovery, AudioLayout, CancellationToken, Format,
    MediaError, MediaService, StreamKind, ToolPaths,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const MAX_STEMS: usize = 66;
pub(crate) const TIMING_TOLERANCE: f64 = 0.1;
const STEM_FORMAT: Format = Format {
    input: "matroska",
    output: "matroska",
};

#[derive(Clone, Debug)]
pub struct Stem {
    pub index: u32,
    pub path: PathBuf,
    pub title: String,
    /// Capture-clock time of the first packet. Older engine spools may already
    /// carry capture-clock PTS and omit this field.
    pub first_audio_frame_us: Option<i64>,
}

/// Write a verified new file. A failed remux leaves the inputs and destination alone.
pub fn remux(
    tools: &ToolPaths,
    base: &Path,
    stems: &[Stem],
    origin_us: i64,
    output: &Path,
    layout: Option<&AudioLayout>,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    cancel.check()?;
    let estimate = estimate(base, stems)?;
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let available = recovery::free_space(parent)?;
    if available < estimate {
        return Err(MediaError::InsufficientSpace {
            needed: estimate,
            available,
        });
    }
    let stage = tempfile::Builder::new()
        .prefix(".shadowless-stems-")
        .tempfile_in(parent)?;
    remux_to_stage(
        tools,
        Format::for_path(base)?,
        base,
        stems,
        origin_us,
        stage.path(),
        layout,
        false,
        cancel,
    )?;
    cancel.check()?;
    stage.as_file().sync_all()?;
    stage
        .persist_noclobber(output)
        .map_err(|error| error.error)?;
    Ok(())
}

/// Use the existing Recovery Store transaction, including its space check,
/// original-file check, durable backup and atomic replacement. The callback
/// journals the identity of the verified stage before replacement is attempted.
#[allow(clippy::too_many_arguments)]
pub fn publish(
    store: &recovery::RecoveryStore,
    tools: &ToolPaths,
    base: &Path,
    stems: &[Stem],
    origin_us: i64,
    layout: Option<&AudioLayout>,
    cancel: &CancellationToken,
    before_publish: impl FnOnce(&Path) -> Result<(), MediaError>,
) -> Result<PathBuf, MediaError> {
    cancel.check()?;
    let transaction = store.begin_replace(base, estimate(base, stems)?)?;
    remux_to_stage(
        tools,
        Format::for_path(base)?,
        base,
        stems,
        origin_us,
        transaction.path(),
        layout,
        true,
        cancel,
    )?;
    cancel.check()?;
    before_publish(transaction.path())?;
    transaction.publish(cancel)
}

/// Probe the exact inode held by the spool worker, with the recording's format.
#[cfg(target_os = "linux")]
pub fn probe_held(
    tools: &ToolPaths,
    recording: &Path,
    file: &fs::File,
    cancel: &CancellationToken,
) -> Result<crate::ClipInfo, MediaError> {
    let service = MediaService::new("/", tools.clone())?;
    service.probe_clip(
        &recovery::spool::fd_path(file, true),
        Format::for_path(recording)?,
        cancel,
    )
}

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
pub fn publish_held(
    store: &recovery::RecoveryStore,
    tools: &ToolPaths,
    base: &Path,
    parent: &fs::File,
    original: &fs::File,
    stems: &[(Stem, fs::File)],
    origin_us: i64,
    layout: Option<&AudioLayout>,
    expected_base_streams: Option<u32>,
    inventory: serde_json::Value,
    cancel: &CancellationToken,
    receipt: impl FnOnce(&recovery::SpoolProof) -> Result<(), MediaError>,
) -> Result<PathBuf, MediaError> {
    cancel.check()?;
    if stems.is_empty() || stems.len() > MAX_STEMS {
        return Err(MediaError::InvalidSource("Invalid number of audio stems"));
    }
    let mut bytes = original.metadata()?.len();
    let inputs = stems
        .iter()
        .map(|(stem, file)| {
            bytes = bytes.saturating_add(file.metadata()?.len());
            let mut stem = stem.clone();
            stem.path = recovery::spool::fd_path(file, true);
            Ok(stem)
        })
        .collect::<Result<Vec<_>, MediaError>>()?;
    let estimate = recovery::export_bound(bytes).saturating_add(1024 * 1024);
    let format = Format::for_path(base)?;
    let input = recovery::spool::fd_path(original, true);
    store.publish_spool(
        base,
        parent,
        original,
        estimate,
        inventory,
        cancel,
        |stage| {
            if let Some(expected) = expected_base_streams {
                let probe = probe_held(tools, base, original, cancel)?;
                let count = probe
                    .streams
                    .iter()
                    .filter(|s| matches!(s.kind, StreamKind::Audio | StreamKind::Video))
                    .count();
                if count != expected as usize {
                    return Err(MediaError::InvalidSource(
                        "Recording stream count differs from the unmuxed base",
                    ));
                }
            }
            remux_to_stage(
                tools,
                format,
                &input,
                &inputs,
                origin_us,
                &recovery::spool::fd_path(stage, true),
                layout,
                true,
                cancel,
            )
        },
        receipt,
    )
}

fn estimate(base: &Path, stems: &[Stem]) -> Result<u64, MediaError> {
    if stems.is_empty() || stems.len() > MAX_STEMS {
        return Err(MediaError::InvalidSource("Invalid number of audio stems"));
    }
    let file_len = |path: &Path| -> Result<u64, MediaError> {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Err(MediaError::InvalidSource(
                "Expected a nonempty recording or stem",
            ));
        }
        Ok(metadata.len())
    };
    let mut bytes = file_len(base)?;
    for stem in stems {
        bytes = bytes.saturating_add(file_len(&stem.path)?);
    }
    Ok(recovery::export_bound(bytes).saturating_add(1024 * 1024))
}

#[derive(Deserialize)]
struct Timing {
    streams: Vec<TimedStream>,
    format: TimedFormat,
}

#[derive(Deserialize)]
struct TimedStream {
    codec_type: String,
    start_time: Option<String>,
}

#[derive(Deserialize)]
struct TimedFormat {
    start_time: Option<String>,
}

fn timing(
    tools: &ToolPaths,
    path: &Path,
    format: Format,
    cancel: &CancellationToken,
) -> Result<Timing, MediaError> {
    let mut command = Command::new(&tools.ffprobe);
    command.args([
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type,start_time:format=start_time",
        "-of",
        "json",
    ]);
    input_options(&mut command, format);
    command.arg("-i").arg(path);
    let bytes = process::run(
        command,
        cancel,
        Duration::from_secs(15),
        process::read_probe,
        || {},
    )?;
    serde_json::from_slice(&bytes).map_err(MediaError::InvalidProbe)
}

fn seconds(value: &Option<String>) -> Option<f64> {
    value
        .as_ref()?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

#[allow(clippy::too_many_arguments)]
fn remux_to_stage(
    tools: &ToolPaths,
    format: Format,
    base: &Path,
    stems: &[Stem],
    origin_us: i64,
    stage: &Path,
    layout: Option<&AudioLayout>,
    reject_already_muxed: bool,
    cancel: &CancellationToken,
) -> Result<(), MediaError> {
    let service = MediaService::new(
        base.parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
        tools.clone(),
    )?;
    let before = service.probe_clip(base, format, cancel)?;
    if before.video().is_none() {
        return Err(MediaError::NoVideo);
    }
    let chapters = service.probe_chapters(base, format, cancel)?;
    let duration = before.duration.as_secs_f64();
    let base_start =
        seconds(&timing(tools, base, format, cancel)?.format.start_time).unwrap_or(0.0);
    let tracks: Vec<_> = before
        .streams
        .iter()
        .filter(|track| track.kind == StreamKind::Audio)
        .collect();
    let count = stems.len();
    let stems: BTreeMap<_, _> = stems.iter().map(|stem| (stem.index, stem)).collect();
    if count != stems.len()
        || count
            != stems
                .values()
                .map(|stem| &stem.path)
                .collect::<std::collections::HashSet<_>>()
                .len()
    {
        return Err(MediaError::InvalidSource("Repeated audio stem file"));
    }
    // The same names on the base may be evidence of a successful engine
    // replacement interrupted before it could remove its spool.
    if reject_already_muxed
        && tracks.len() >= count
        && tracks[tracks.len() - count..]
            .iter()
            .zip(stems.values())
            .all(|(track, stem)| track.title() == Some(&stem.title))
    {
        return Err(MediaError::InvalidSource(
            "Recording may already contain these stems",
        ));
    }

    let mut command = Command::new(&tools.ffmpeg);
    command.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-xerror",
        "-copyts",
    ]);
    input_options(&mut command, format);
    command.arg("-i").arg(base);
    let mut expected_starts = Vec::with_capacity(stems.len());
    for stem in stems.values() {
        if stem.title.trim().is_empty() || stem.title.contains('\0') {
            return Err(MediaError::InvalidSource("Invalid audio stem title"));
        }
        let timing = timing(tools, &stem.path, STEM_FORMAT, cancel)?;
        let [track] = timing.streams.as_slice() else {
            return Err(MediaError::InvalidSource(
                "Expected one audio stream per stem",
            ));
        };
        let pts = seconds(&track.start_time)
            .or_else(|| seconds(&timing.format.start_time))
            .filter(|_| track.codec_type == "audio")
            .ok_or(MediaError::InvalidSource(
                "Audio stem start time is unavailable",
            ))?;
        let capture_start = stem.first_audio_frame_us.map_or(pts, |us| us as f64 / 1e6);
        let relative = capture_start - origin_us as f64 / 1e6;
        if relative >= duration {
            return Err(MediaError::InvalidSource(
                "Audio stem starts outside the recording",
            ));
        }
        let start = relative.max(0.0);
        expected_starts.push(base_start + start);
        command.args(["-itsoffset", &format!("{:.6}", base_start + relative - pts)]);
        input_options(&mut command, STEM_FORMAT);
        command.arg("-i").arg(&stem.path);
    }

    command.args([
        "-map",
        "0",
        "-map_metadata",
        "0",
        "-map_chapters",
        "0",
        "-c",
        "copy",
        "-copy_unknown",
        "-avoid_negative_ts",
        "disabled",
    ]);
    let mut chapter_tracks = 0;
    for track in chapters
        .streams
        .iter()
        .filter(|track| chapters.is_chapter_track(track, format))
    {
        command.args(["-map", &format!("-0:{}", track.index)]);
        chapter_tracks += 1;
    }
    chapters.map_mp4_track_titles(&mut command, format);
    if format.input == "mov" {
        command.args([
            "-write_tmcd",
            "0",
            "-movflags",
            "+faststart+use_metadata_tags",
        ]);
    } else if format.output == "matroska" {
        command.args(["-default_mode", "passthrough"]);
    }

    for (position, stem) in stems.values().enumerate() {
        let selector = format!("-metadata:s:a:{}", tracks.len() + position);
        // With copyts, input seeking can still retain keyframe preroll. Drop
        // just this stem's out-of-window packets by their offset output PTS.
        // amount=0 keeps every retained packet byte-for-byte.
        let window = format!(
            "noise=amount=0:drop='lt(pts*tb,{base_start:.6})+gte(pts*tb,{:.6})'",
            base_start + duration
        );
        command.args([
            "-map",
            &format!("{}:a:0", position + 1),
            &selector,
            &format!("title={}", stem.title),
            &selector,
            &format!("handler_name={}", stem.title),
            &format!("-disposition:a:{}", tracks.len() + position),
            "0",
            &format!("-bsf:a:{}", tracks.len() + position),
            &window,
        ]);
    }
    // A previous tag describes only the base streams. The caller can supply
    // the complete replacement layout when it knows the live routing.
    audio_layout::map_layout(&mut command, format, layout);
    command.args(["-f", format.output, "-y"]).arg(stage);
    crate::chapters::run_to_file(command, cancel)?;

    let after = service.probe_clip(stage, format, cancel)?;
    let after_chapters = service.probe_chapters(stage, format, cancel)?;
    let after_chapter_tracks = after_chapters
        .streams
        .iter()
        .filter(|track| after_chapters.is_chapter_track(track, format))
        .count();
    let after_audio: Vec<_> = after
        .streams
        .iter()
        .filter(|track| track.kind == StreamKind::Audio)
        .collect();
    let after_timing = timing(tools, stage, format, cancel)?;
    let appended = after_timing
        .streams
        .iter()
        .filter(|track| track.codec_type == "audio")
        .skip(tracks.len());
    let before_chapters = chapters.chapters();
    let after_markers = after_chapters.chapters();
    let chapters_kept = before_chapters.len() == after_markers.len()
        && before_chapters
            .iter()
            .zip(after_markers)
            .all(|(before, after)| {
                before.title == after.title
                    && (before.start - after.start).abs() <= 0.0011
                    && (before.end - after.end).abs() <= 0.0011
            });
    if after.video().is_none()
        || (after.duration.as_secs_f64() - duration).abs() > TIMING_TOLERANCE
        || !chapters_kept
        || after.streams.len() - after_chapter_tracks
            != before.streams.len() - chapter_tracks + stems.len()
        || after_audio.len() != tracks.len() + stems.len()
        || after_audio
            .iter()
            .skip(tracks.len())
            .zip(stems.values())
            .any(|(track, stem)| track.title() != Some(&stem.title))
        || appended.zip(expected_starts).any(|(track, time)| {
            seconds(&track.start_time).is_none_or(|start| (start - time).abs() > TIMING_TOLERANCE)
        })
        || layout.is_some_and(|layout| !after_chapters.audio_layout_matches(format, layout))
    {
        return Err(MediaError::InvalidExport);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    fn has_tools() -> bool {
        ["ffmpeg", "ffprobe"].iter().all(|name| {
            Command::new(name)
                .arg("-version")
                .output()
                .is_ok_and(|out| out.status.success())
        })
    }

    fn ffmpeg(args: &[&str], output: &Path) {
        assert!(Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-y"])
            .args(args)
            .arg(output)
            .status()
            .unwrap()
            .success());
    }

    #[test]
    fn stem_remux_preserves_late_audio_order_chapters_and_metadata() {
        if !has_tools() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base.mp4");
        let early = dir.path().join("early.mkv");
        let late = dir.path().join("late.mkv");
        let output = dir.path().join("result.mp4");
        ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=96x64:r=12",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440",
                "-t",
                "4",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "-metadata",
                "comment=keep me",
                "-movflags",
                "+use_metadata_tags",
                "-metadata",
                "shadowless_audio_layout=old",
            ],
            &base,
        );
        crate::embed_chapters(
            &base,
            &[crate::Marker {
                t: 1.0,
                label: "Checkpoint".into(),
            }],
        )
        .unwrap();
        for path in [&early, &late] {
            ffmpeg(
                &[
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=620",
                    "-t",
                    "1",
                    "-c:a",
                    "aac",
                ],
                path,
            );
        }
        let tools = ToolPaths::default();
        let cancel = CancellationToken::new();
        let stems = [
            Stem {
                index: 9,
                path: late,
                title: "App: Late".into(),
                first_audio_frame_us: Some(3_000_000),
            },
            Stem {
                index: 4,
                path: early,
                title: "PC (other)".into(),
                first_audio_frame_us: Some(1_000_000),
            },
        ];
        let original = fs::read(&base).unwrap();
        remux(&tools, &base, &stems, 1_000_000, &output, None, &cancel).unwrap();
        assert_eq!(fs::read(&base).unwrap(), original);
        let json: serde_json::Value = serde_json::from_slice(
            &Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_streams",
                    "-show_chapters",
                    "-show_format",
                    "-of",
                    "json",
                ])
                .arg(&output)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        assert_eq!(json["format"]["tags"]["comment"], "keep me");
        assert!(json["format"]["tags"]["shadowless_audio_layout"].is_null());
        assert!(json["chapters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["tags"]["title"] == "Checkpoint"));
        for (i, title, time) in [(2, "PC (other)", 0.0), (3, "App: Late", 2.0)] {
            assert_eq!(json["streams"][i]["tags"]["handler_name"], title);
            let start: f64 = json["streams"][i]["start_time"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            assert!((start - time).abs() < 0.05, "{start}");
        }
    }

    #[test]
    fn stem_remux_clips_pre_origin_and_trailing_audio_to_the_base_window() {
        if !has_tools() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base.mkv");
        let stem = dir.path().join("long.mkv");
        let output = dir.path().join("result.mkv");
        ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=96x64:r=12",
                "-t",
                "2",
                "-c:v",
                "mpeg4",
            ],
            &base,
        );
        ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=820",
                "-t",
                "8",
                "-c:a",
                "aac",
            ],
            &stem,
        );
        let stems = [Stem {
            index: 0,
            path: stem,
            title: "App: Long".into(),
            first_audio_frame_us: Some(0),
        }];
        let tools = ToolPaths::default();
        let cancel = CancellationToken::new();
        remux(&tools, &base, &stems, 3_000_000, &output, None, &cancel).unwrap();
        let result = MediaService::new(dir.path(), tools)
            .unwrap()
            .probe(&output, &cancel)
            .unwrap();
        assert_eq!(result.streams.len(), 2);
        assert!(result.duration.abs_diff(Duration::from_secs(2)) < Duration::from_millis(100));
    }

    #[test]
    fn stem_remux_missing_file_does_not_modify_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base.mkv");
        let output = dir.path().join("result.mkv");
        fs::write(&base, "original").unwrap();
        let stems = [Stem {
            index: 0,
            path: dir.path().join("missing.mkv"),
            title: "Missing".into(),
            first_audio_frame_us: Some(0),
        }];
        assert!(remux(
            &ToolPaths::default(),
            &base,
            &stems,
            0,
            &output,
            None,
            &CancellationToken::new()
        )
        .is_err());
        assert_eq!(fs::read(&base).unwrap(), b"original");
        assert!(!output.exists());
    }
}
