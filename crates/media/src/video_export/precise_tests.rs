use super::*;
use crate::{
    AudioSelection, Destination, ExportRequest, MediaService, ToolPaths, TrimMode, TrimRequest,
};
use serde_json::Value;

fn run(command: &mut Command) -> Vec<u8> {
    let result = command.output().unwrap();
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

fn probe(tools: &ToolPaths, clip: &Path, args: &[&str]) -> Value {
    serde_json::from_slice(&run(Command::new(&tools.ffprobe)
        .args(["-v", "error", "-of", "json"])
        .args(args)
        .arg(clip)))
    .unwrap()
}

fn seconds(value: &Value) -> f64 {
    value.as_str().unwrap().parse().unwrap()
}

fn precise_60fps(name: &str, encoder: VideoEncoder, resolution: &str) {
    let fixture_tools = ToolPaths::default();
    let tools = ToolPaths {
        ffmpeg: std::env::var_os("SHADOWLESS_TEST_FFMPEG")
            .map_or(fixture_tools.ffmpeg.clone(), PathBuf::from),
        ffprobe: std::env::var_os("SHADOWLESS_TEST_FFPROBE")
            .map_or(fixture_tools.ffprobe.clone(), PathBuf::from),
    };
    if !Command::new(&tools.ffmpeg)
        .arg("-version")
        .output()
        .is_ok_and(|out| out.status.success())
    {
        eprintln!("Skipping {name}: FFmpeg is unavailable");
        return;
    }
    let listed = run(Command::new(&tools.ffmpeg).args(["-hide_banner", "-encoders"]));
    if !String::from_utf8_lossy(&listed)
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
    {
        eprintln!("Skipping {name}: encoder is unavailable");
        return;
    }
    let retained = std::env::var_os("SHADOWLESS_TEST_CLIPS");
    let directory = match &retained {
        Some(dir) => tempfile::tempdir_in(dir),
        None => tempfile::tempdir(),
    }
    .unwrap();
    let root = directory.path();
    let source = root.join("source.mp4");
    let titles = ["Game", "Mic", "Chat"];
    let mut fixture = Command::new(&fixture_tools.ffmpeg);
    fixture.args([
        "-nostdin",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        &format!("testsrc2=size={resolution}:rate=60:duration=5"),
    ]);
    for hz in [440, 880, 1320] {
        fixture.args([
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={hz}:sample_rate=48000:duration=5"),
        ]);
    }
    fixture.args([
        "-map",
        "0:v",
        "-map",
        "1:a",
        "-map",
        "2:a",
        "-map",
        "3:a",
        "-c:v",
        "mpeg4",
        "-q:v",
        "3",
        "-threads:v",
        "4",
        "-g",
        "60",
        "-bf",
        "0",
        "-c:a",
        "aac",
        "-c:a:1",
        "libopus",
    ]);
    for (position, title) in titles.iter().enumerate() {
        fixture.args([
            &format!("-metadata:s:a:{position}"),
            &format!("handler_name={title}"),
        ]);
    }
    run(fixture.arg(&source));

    let original = std::fs::read(&source).unwrap();
    let mut service = MediaService::new(root, tools.clone()).unwrap();
    service.forced_video_encoder = Some(encoder);
    let trim = TrimRequest {
        mode: TrimMode::Precise,
        source: &source,
        start: Duration::from_secs(1),
        end: Duration::from_secs(4),
        audio: AudioSelection::All,
    };
    let cancel = CancellationToken::new();
    let settings = ExportSettings::default();
    for merge_audio in [false, true] {
        let output = service
            .export(
                ExportRequest {
                    trim,
                    merge_audio,
                    settings: &settings,
                    destination: Destination::NewFile,
                },
                &cancel,
                |_| {},
            )
            .unwrap();
        let info = probe(&tools, &output, &["-show_streams", "-show_format"]);
        let streams = info["streams"].as_array().unwrap();
        let video = &streams[0];
        assert_eq!(video["codec_name"], "h264");
        if matches!(encoder, VideoEncoder::OpenH264) {
            assert_eq!(video["profile"], "High");
        }
        assert_eq!(video["avg_frame_rate"], "60/1");
        let frame = 1.0 / 60.0;
        let duration = seconds(&info["format"]["duration"]);
        assert!(
            (duration - 3.0).abs() <= frame,
            "{name}, merge={merge_audio}: duration={duration}"
        );
        let picture_start = seconds(&video["start_time"]);
        let audio = &streams[1..];
        let expected = if merge_audio {
            &[("Mix", "aac")][..]
        } else {
            &[("Game", "aac"), ("Mic", "opus"), ("Chat", "aac")]
        };
        assert_eq!(audio.len(), expected.len());
        let mut max_delta = 0.0_f64;
        for (track, (title, codec)) in audio.iter().zip(expected) {
            assert_eq!(track["codec_type"], "audio");
            assert_eq!(track["tags"]["handler_name"], *title);
            assert_eq!(track["codec_name"], *codec);
            max_delta = max_delta.max((seconds(&track["start_time"]) - picture_start).abs());
        }
        assert!(
            max_delta <= frame,
            "{name}, merge={merge_audio}: A/V start delta={max_delta}"
        );
        let frames = probe(
            &tools,
            &output,
            &[
                "-select_streams",
                "v:0",
                "-show_frames",
                "-show_entries",
                "frame=key_frame,pts_time",
            ],
        );
        let frames = frames["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 180);
        assert_eq!(frames[0]["key_frame"], 1);
        for pair in frames.windows(2) {
            let delta = seconds(&pair[1]["pts_time"]) - seconds(&pair[0]["pts_time"]);
            assert!(
                (delta - frame).abs() < 0.000_002,
                "{name}: uneven frame spacing: {delta}"
            );
        }
        println!(
            "{name} {resolution} merge={merge_audio}: {duration:.6}s, A/V delta={max_delta:.6}s, {} frames, {}",
            frames.len(),
            output.display()
        );
    }

    // A Fast export can keep the original packets. The hashes also detect accidental transcoding.
    let fast = service
        .trim(
            TrimRequest {
                mode: TrimMode::Fast,
                start: Duration::ZERO,
                ..trim
            },
            &cancel,
            |_| {},
        )
        .unwrap();
    for position in 0..3 {
        let selector = format!("a:{position}");
        let args = [
            "-select_streams",
            selector.as_str(),
            "-show_packets",
            "-show_entries",
            "packet=data_hash",
            "-show_data_hash",
            "SHA256",
        ];
        let input = probe(&tools, &source, &args);
        let output = probe(&tools, &fast, &args);
        let packet_hashes = |report: &Value| -> Vec<String> {
            report["packets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|packet| packet["data_hash"].as_str().unwrap().to_owned())
                .collect()
        };
        let source_packets = packet_hashes(&input);
        let output_packets = packet_hashes(&output);
        assert!(
            !output_packets.is_empty()
                && source_packets
                    .windows(output_packets.len())
                    .any(|part| part == output_packets),
            "Fast trim changed packets in audio track {position}"
        );
    }
    assert_eq!(std::fs::read(source).unwrap(), original);
    if retained.is_some() {
        println!("Retained {name} fixtures in {}", directory.keep().display());
    }
}

#[test]
fn precise_1080p60_libx264() {
    precise_60fps("libx264", VideoEncoder::X264, "1920x1080");
}

#[test]
fn precise_1080p60_libopenh264() {
    precise_60fps("libopenh264", VideoEncoder::OpenH264, "1920x1080");
}

#[test]
fn precise_1440p60_libopenh264() {
    precise_60fps("libopenh264", VideoEncoder::OpenH264, "2560x1440");
}
