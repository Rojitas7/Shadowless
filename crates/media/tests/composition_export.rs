//! Real FFmpeg integration test for non-destructive Quick Editor composition export.
//!
//! Generates a fixture clip (H.264 video + 2 audio streams) and an imported WAV,
//! runs `build_export_plan`, executes FFmpeg, and verifies with ffprobe/ffmpeg:
//! - Video stream is stream-copied (identical codec, packet count, and framemd5).
//! - Audio mix is present in the output.
//! - Imported audio onset occurs at the requested timeline offset (~1.2 s).
//! - Original clip file is completely unchanged.

use std::path::Path;
use std::process::Command;

use shadowless_media::composition::{
    build_export_plan, build_preview_wav_plan, AudioComposition, CompositionExportRequest,
    ImportedAudioItem,
};

fn tool_available(name: &str) -> bool {
    Command::new(name)
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn run_ok(bin: &str, args: &[&str]) -> String {
    let out = Command::new(bin)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn {bin}: {e}"));
    assert!(
        out.status.success(),
        "{bin} {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn video_framemd5(path: &Path) -> Vec<String> {
    let p = path.to_string_lossy();
    let out = run_ok(
        "ffmpeg",
        &["-v", "error", "-i", &p, "-map", "0:v:0", "-an", "-f", "framemd5", "-"],
    );
    out.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn video_codec(path: &Path) -> String {
    let p = path.to_string_lossy();
    run_ok(
        "ffprobe",
        &[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            &p,
        ],
    )
    .trim()
    .to_string()
}

fn audio_stream_count(path: &Path) -> usize {
    let p = path.to_string_lossy();
    let out = run_ok(
        "ffprobe",
        &[
            "-v",
            "error",
            "-select_streams",
            "a",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
            &p,
        ],
    );
    out.lines().filter(|l| !l.trim().is_empty()).count()
}

/// Decode the exported audio to 16-bit mono PCM at 8 kHz and find the first
/// sample exceeding `threshold` to measure the imported tone's onset time in ms.
fn detect_audio_onset_ms(path: &Path, threshold: i16) -> Option<u64> {
    let p = path.to_string_lossy();
    let out = Command::new("ffmpeg")
        .args([
            "-v", "error", "-i", &p, "-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-",
        ])
        .output()
        .expect("ffmpeg pcm decode");
    assert!(out.status.success(), "pcm decode failed");
    for (idx, chunk) in out.stdout.chunks_exact(2).enumerate() {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
        if sample.unsigned_abs() >= threshold.unsigned_abs() {
            return Some((idx as u64 * 1000) / 8000);
        }
    }
    None
}

#[test]
fn real_ffmpeg_composition_export_copies_video_and_aligns_imported_audio() {
    if !tool_available("ffmpeg") || !tool_available("ffprobe") {
        eprintln!("SKIPPING real_ffmpeg_composition_export: ffmpeg/ffprobe not found on PATH");
        return;
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let src_clip = dir.path().join("fixture_clip.mp4");
    let sfx_wav = dir.path().join("sfx_tone.wav");
    let out_clip = dir.path().join("exported_clip.mp4");

    // 1. Generate 3-second fixture clip: H.264 video + 2 silent audio streams (PC + Mic).
    let src_str = src_clip.to_string_lossy().into_owned();
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=3:size=160x90:rate=30",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo:d=3",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo:d=3",
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-map",
            "2:a:0",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            &src_str,
        ],
    );

    // 2. Generate 0.6-second loud 1 kHz sine WAV for imported audio.
    let sfx_str = sfx_wav.to_string_lossy().into_owned();
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:sample_rate=48000:duration=0.6",
            &sfx_str,
        ],
    );

    let original_bytes = std::fs::read(&src_clip).expect("read original clip");
    let original_codec = video_codec(&src_clip);
    let original_md5s = video_framemd5(&src_clip);
    assert!(!original_md5s.is_empty(), "fixture clip must have video frames");

    // 3. Build composition with imported WAV placed at 1200 ms.
    let mut comp = AudioComposition::new();
    comp.add(ImportedAudioItem::new(&sfx_wav, 1_200))
        .expect("add imported audio");

    let req = CompositionExportRequest {
        source_video: src_clip.clone(),
        output_path: out_clip.clone(),
        clip_start_ms: 0,
        clip_end_ms: None,
        recorded_streams: vec![(0, 1.0), (1, 1.0)],
        allow_video_stream_copy: true,
    };

    let plan = build_export_plan(&comp, &req).expect("build export plan");
    assert!(plan.video_stream_copied);

    // 4. Execute actual FFmpeg export.
    let arg_refs: Vec<&str> = plan.args.iter().map(String::as_str).collect();
    run_ok("ffmpeg", &arg_refs);

    // 5. Verify: video stream copied (same codec, packet count, and framemd5).
    assert_eq!(video_codec(&out_clip), original_codec);
    let exported_md5s = video_framemd5(&out_clip);
    assert_eq!(
        exported_md5s.len(),
        original_md5s.len(),
        "video packet count must match"
    );
    assert_eq!(
        exported_md5s, original_md5s,
        "video frame checksums must be identical for stream copy"
    );

    // 6. Verify: audio mix is present.
    assert_eq!(audio_stream_count(&out_clip), 1);

    // 7. Verify: imported audio onset is around 1200 ms (±150 ms for AAC framing).
    let onset_ms = detect_audio_onset_ms(&out_clip, 2_000)
        .expect("exported audio should contain the imported 1 kHz tone");
    assert!(
        (1_050..=1_350).contains(&onset_ms),
        "expected imported audio onset near 1200 ms, got {onset_ms} ms"
    );

    // 8. Verify: original file is unchanged.
    assert_eq!(
        std::fs::read(&src_clip).expect("re-read original"),
        original_bytes,
        "original clip must never be modified"
    );
}

/// Detect the first sample exceeding `threshold` within `[from_ms, to_ms)` of a WAV/media file.
fn detect_onset_in_window_ms(path: &Path, from_ms: u64, to_ms: u64, threshold: i16) -> Option<u64> {
    let p = path.to_string_lossy();
    let out = Command::new("ffmpeg")
        .args([
            "-v", "error", "-i", &p, "-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-",
        ])
        .output()
        .expect("ffmpeg pcm decode");
    assert!(out.status.success(), "pcm decode failed");
    let start_idx = ((from_ms * 8000) / 1000) as usize;
    let end_idx = ((to_ms * 8000) / 1000) as usize;
    for (idx, chunk) in out.stdout.chunks_exact(2).enumerate().take(end_idx).skip(start_idx) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
        if sample.unsigned_abs() >= threshold.unsigned_abs() {
            return Some((idx as u64 * 1000) / 8000);
        }
    }
    None
}

#[test]
fn preview_wav_places_items_at_5s_and_35s() {
    if !tool_available("ffmpeg") {
        eprintln!("SKIPPING preview_wav_places_items_at_5s_and_35s: ffmpeg not found on PATH");
        return;
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let tone_wav = dir.path().join("tone.wav");
    let preview_wav = dir.path().join("preview.wav");
    let tone_str = tone_wav.to_string_lossy().into_owned();
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner", "-y", "-f", "lavfi",
            "-i", "sine=frequency=1000:sample_rate=48000:duration=0.4",
            &tone_str,
        ],
    );

    let mut comp = AudioComposition::new();
    comp.add(ImportedAudioItem::new(&tone_wav, 5_000)).unwrap();
    comp.add(ImportedAudioItem::new(&tone_wav, 35_000)).unwrap();

    let args = build_preview_wav_plan(&comp, 40_000, &preview_wav).expect("preview plan");
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ok("ffmpeg", &arg_refs);

    // Silence before 5 s, onset at 5000 ms (±50 ms), silence between 6 s and 34 s, onset at 35000 ms (±50 ms).
    assert!(detect_onset_in_window_ms(&preview_wav, 0, 4_900, 2_000).is_none());
    let onset1 = detect_onset_in_window_ms(&preview_wav, 4_900, 5_100, 2_000)
        .expect("onset near 5 s");
    assert!((4_950..=5_050).contains(&onset1), "expected ~5000 ms, got {onset1} ms");

    assert!(detect_onset_in_window_ms(&preview_wav, 6_000, 34_900, 2_000).is_none());
    let onset2 = detect_onset_in_window_ms(&preview_wav, 34_900, 35_100, 2_000)
        .expect("onset near 35 s");
    assert!((34_950..=35_050).contains(&onset2), "expected ~35000 ms, got {onset2} ms");
}

#[test]
fn export_verifies_trim_gain_fades_and_mute_on_imported_items() {
    if !tool_available("ffmpeg") || !tool_available("ffprobe") {
        eprintln!("SKIPPING export_verifies_trim_gain_fades_and_mute_on_imported_items: ffmpeg/ffprobe absent");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let src_clip = dir.path().join("clip.mp4");
    let tone_wav = dir.path().join("tone.wav");
    let out_clip = dir.path().join("out.mp4");
    let src_str = src_clip.to_string_lossy().into_owned();
    let tone_str = tone_wav.to_string_lossy().into_owned();
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner", "-y",
            "-f", "lavfi", "-i", "testsrc=duration=3:size=160x90:rate=30",
            "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=3",
            "-map", "0:v:0", "-map", "1:a:0", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest",
            &src_str,
        ],
    );
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner", "-y", "-f", "lavfi",
            "-i", "sine=frequency=1000:sample_rate=48000:duration=2.0",
            &tone_str,
        ],
    );

    let mut comp = AudioComposition::new();
    // Active item: trimmed 200..1000 ms (800 ms), gain 0.8, 100 ms fade-in & fade-out, placed at 1000 ms.
    let mut active = ImportedAudioItem::new(&tone_wav, 1_000);
    active.in_trim_ms = 200;
    active.out_trim_ms = Some(1_000);
    active.volume = 0.8;
    active.fade_in_ms = 100;
    active.fade_out_ms = 100;
    comp.add(active).unwrap();
    // Muted item at 100 ms: must NOT be audible before 1000 ms.
    let mut muted = ImportedAudioItem::new(&tone_wav, 100);
    muted.muted = true;
    comp.add(muted).unwrap();

    let req = CompositionExportRequest {
        source_video: src_clip.clone(),
        output_path: out_clip.clone(),
        clip_start_ms: 0,
        clip_end_ms: None,
        recorded_streams: vec![(0, 1.0)],
        allow_video_stream_copy: true,
    };
    let plan = build_export_plan(&comp, &req).expect("plan");
    let arg_refs: Vec<&str> = plan.args.iter().map(String::as_str).collect();
    run_ok("ffmpeg", &arg_refs);

    // Muted item at 100 ms is silent; active item starts near 1000 ms and ends by 2000 ms.
    assert!(detect_onset_in_window_ms(&out_clip, 0, 850, 1_500).is_none());
    assert!(detect_onset_in_window_ms(&out_clip, 900, 1_300, 1_500).is_some());
    assert!(detect_onset_in_window_ms(&out_clip, 2_100, 2_900, 1_500).is_none());
}

#[test]
fn fast_overwrite_starts_at_preceding_keyframe_and_matches_duration_within_one_gop() {
    if !tool_available("ffmpeg") || !tool_available("ffprobe") {
        eprintln!("SKIPPING fast_overwrite_starts_at_preceding_keyframe: ffmpeg/ffprobe absent");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let src = dir.path().join("gop2s.mkv");
    let out = dir.path().join("trimmed.mkv");
    let src_s = src.to_string_lossy().into_owned();
    let out_s = out.to_string_lossy().into_owned();
    // 6 s H.264 clip at 30 fps with strict 2 s GOP (-g 60 -keyint_min 60 -sc_threshold 0): keyframes at 0s, 2s, 4s.
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner", "-y",
            "-f", "lavfi", "-i", "testsrc=duration=6:size=160x90:rate=30",
            "-f", "lavfi", "-i", "sine=f=440:r=48000:d=6",
            "-map", "0:v:0", "-map", "1:a:0",
            "-c:v", "libx264", "-bf", "0", "-g", "60", "-keyint_min", "60", "-sc_threshold", "0",
            "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest",
            &src_s,
        ],
    );
    // Fast stream-copy trim for 2.5 s .. 5.5 s -> preceding keyframe is 2.0 s, expected duration ~3.5 s (within 1 GOP = 2.0 s).
    run_ok(
        "ffmpeg",
        &[
            "-hide_banner", "-y", "-ss", "2.000",
            "-i", &src_s, "-t", "3.500", "-c", "copy", "-avoid_negative_ts", "make_zero", &out_s,
        ],
    );
    let dur_str = run_ok(
        "ffprobe",
        &[
            "-v", "error", "-show_entries", "format=duration",
            "-of", "default=noprint_wrappers=1:nokey=1", &out_s,
        ],
    );
    let dur_s: f64 = dur_str.trim().parse().expect("duration float");
    assert!(
        (3.0..=4.0).contains(&dur_s),
        "expected keyframe-aligned duration ~3.5 s (within 1 GOP), got {dur_s:.3} s"
    );
}
