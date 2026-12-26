use std::path::Path;
use std::process::Command;
use std::time::Duration;

use shadowless_media::{
    AudioLayout, CancellationToken, LayoutGroup, LayoutStream, MediaService, StreamKind, ToolPaths,
};

const RATE: usize = 48_000;
const TONES: [usize; 6] = [301, 503, 707, 911, 1103, 1301];

fn ffmpeg(args: &[&str]) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn audio(path: &Path, ordinal: usize) -> Vec<f64> {
    let bytes = ffmpeg(&[
        "-i",
        path.to_str().unwrap(),
        "-map",
        &format!("0:a:{ordinal}"),
        "-ac",
        "1",
        "-ar",
        "48000",
        "-f",
        "f32le",
        "-",
    ]);
    bytes
        .chunks_exact(4)
        .map(|sample| f32::from_le_bytes(sample.try_into().unwrap()) as f64)
        .collect()
}

fn amplitude(samples: &[f64], frequency: usize) -> f64 {
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (index, sample) in samples.iter().enumerate() {
        let phase = std::f64::consts::TAU * (index * frequency) as f64 / RATE as f64;
        real += sample * phase.cos();
        imaginary += sample * phase.sin();
    }
    2.0 * real.hypot(imaginary) / samples.len() as f64
}

fn peak(samples: &[f64]) -> f64 {
    samples
        .iter()
        .map(|sample| sample.abs())
        .fold(0.0, f64::max)
}

#[test]
fn category_mix_preserves_levels_and_video_with_each_stem_on_one_track() {
    // Needs ffmpeg/ffprobe on PATH (skips without, like the other media tool tests).
    if ["ffmpeg", "ffprobe"].iter().any(|tool| !Command::new(tool).arg("-version").output().is_ok_and(|o| o.status.success())) {
        eprintln!("skipping: ffmpeg/ffprobe not available");
        return;
    }
    for (container, encoder, codec) in [("mkv", "libopus", "opus"), ("mp4", "aac", "aac")] {
        let directory = tempfile::tempdir().unwrap();
        let clip = directory.path().join(format!("capture.{container}"));
        let file = clip.to_str().unwrap();
        let mut fixture = vec![
            "-f".to_owned(),
            "lavfi".into(),
            "-i".into(),
            "color=size=64x64:rate=25:duration=2".into(),
        ];
        for (position, tone) in TONES.into_iter().enumerate() {
            // The third stem joins halfway through the clip, on the shared capture clock.
            if position == 2 {
                fixture.extend(["-itsoffset".into(), "1".into()]);
            }
            fixture.extend([
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                format!(
                    "sine=frequency={tone}:sample_rate={RATE}:duration={}",
                    if position == 2 { 1 } else { 2 }
                ),
            ]);
        }
        for input in 0..=TONES.len() {
            fixture.extend(["-map".into(), format!("{input}:0")]);
        }
        fixture.extend(["-c:v", "mpeg4", "-c:a", encoder, "-b:a", "128k", file].map(str::to_owned));
        ffmpeg(&fixture.iter().map(String::as_str).collect::<Vec<_>>());

        let service = MediaService::new(directory.path(), ToolPaths::default()).unwrap();
        let cancel = CancellationToken::new();
        service
            .embed_chapters(
                &clip,
                &[shadowless_media::Marker {
                    t: 0.4,
                    label: "Checkpoint".into(),
                }],
                &cancel,
            )
            .unwrap();
        let chapters = service.chapters(&clip, &cancel).unwrap();
        let before = service.probe(&clip, &cancel).unwrap();
        let video_hash = || {
            ffmpeg(&[
                "-i",
                file,
                "-map",
                "0:v:0",
                "-c",
                "copy",
                "-f",
                "streamhash",
                "-",
            ])
        };
        let original_video = video_hash();
        let original_audio: Vec<_> = (0..TONES.len())
            .map(|ordinal| audio(&clip, ordinal))
            .collect();
        let titles = ["PC", "Game", "Chat", "Music", "Microphone"];
        let groups: Vec<_> = titles
            .iter()
            .map(|title| LayoutGroup::recording_category(title).unwrap())
            .collect();
        let layout = AudioLayout {
            version: AudioLayout::RECORDING_CATEGORIES_VERSION,
            streams: groups
                .iter()
                .enumerate()
                .map(|(ordinal, group)| LayoutStream {
                    audio_index: ordinal as u32,
                    group_id: group.id.clone(),
                    sources: vec![],
                })
                .collect(),
            groups,
        };
        let inputs = [vec![1, 2], vec![4], vec![3, 5], vec![], vec![6]];
        let original = std::fs::read(&clip).unwrap();
        let mut invalid = inputs.clone();
        invalid[3].push(3);
        assert!(service
            .mix_recording_categories(&clip, &before, &layout, &invalid, 128, &cancel)
            .is_err());
        assert_eq!(std::fs::read(&clip).unwrap(), original);
        let broken = MediaService::new(
            directory.path(),
            ToolPaths {
                ffmpeg: "false".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(broken
            .mix_recording_categories(&clip, &before, &layout, &inputs, 128, &cancel)
            .is_err());
        assert_eq!(std::fs::read(&clip).unwrap(), original);
        #[cfg(unix)]
        {
            // Simulate a tool returning success but leaving an invalid output for the probe.
            let empty = MediaService::new(
                directory.path(),
                ToolPaths {
                    ffmpeg: "true".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(empty
                .mix_recording_categories(&clip, &before, &layout, &inputs, 128, &cancel)
                .is_err());
            assert_eq!(std::fs::read(&clip).unwrap(), original);
        }

        let mut reported = Vec::new();
        service
            .mix_recording_categories_with_progress(&clip, &before, &layout, &inputs, 128, &cancel, &mut |fraction| reported.push(fraction))
            .unwrap();
        // FFmpeg's progress reaches Core (shown for long recordings); it only moves forward and stays below done.
        // A clip this short can finish within one FFmpeg stats period; the bench covers long recordings.
        assert!(reported.windows(2).all(|pair| pair[0] < pair[1]) && reported.iter().all(|&f| f > 0.0 && f <= 0.99), "{reported:?}");
        let after = service.probe(&clip, &cancel).unwrap();
        assert!(before.duration.abs_diff(after.duration) <= Duration::from_millis(100));
        assert_eq!(video_hash(), original_video);
        assert_eq!(service.chapters(&clip, &cancel).unwrap(), chapters);
        assert_eq!(after.audio_layout.as_ref(), Some(&layout));
        let tracks: Vec<_> = after
            .streams
            .iter()
            .filter(|stream| stream.kind == StreamKind::Audio)
            .collect();
        assert_eq!(
            tracks
                .iter()
                .map(|track| track.recorded_title().unwrap())
                .collect::<Vec<_>>(),
            titles
        );
        assert!(tracks
            .iter()
            .all(|track| track.codec.as_deref() == Some(codec)));

        for (ordinal, members) in inputs.iter().enumerate() {
            let samples = audio(&clip, ordinal);
            assert!((1.9 * RATE as f64..2.1 * RATE as f64).contains(&(samples.len() as f64)));
            let summed_peak: f64 = members
                .iter()
                .map(|&index| peak(&original_audio[index as usize - 1]))
                .sum();
            assert!(
                peak(&samples) <= summed_peak + 0.02,
                "{container}, {}",
                titles[ordinal]
            );
            for (tone_ordinal, frequency) in TONES.into_iter().enumerate() {
                let second_half = &samples[5 * RATE / 4..7 * RATE / 4];
                let observed = amplitude(second_half, frequency);
                if members.contains(&(tone_ordinal as u32 + 1)) {
                    let input_level = amplitude(
                        &original_audio[tone_ordinal][RATE / 4..3 * RATE / 4],
                        frequency,
                    );
                    assert!(
                        (observed - input_level).abs() < 0.018,
                        "{container}, {}, {frequency} Hz: {observed} vs {input_level}",
                        titles[ordinal]
                    );
                } else {
                    assert!(
                        observed < 0.005,
                        "{container}, {}, unexpected {frequency} Hz",
                        titles[ordinal]
                    );
                }
            }
            // The late stem contributes silence before its arrival, while the other Chat stem continues.
            assert!(amplitude(&samples[RATE / 4..3 * RATE / 4], TONES[2]) < 0.005);
        }
    }
}
