//! Manual measurement of the Linux Groups save step on a large clip (not run by default):
//! SHADOWLESS_BENCH_CLIP=/path/clip.mkv cargo +stable test --release -p shadowless-media \
//!   --test recording_categories_bench -- --ignored --nocapture
//! The clip's audio must be: PC (other), Microphone, then app stems (Game, Chat, Music, PC apps). It is rewritten in place.
use shadowless_media::{AudioLayout, CancellationToken, LayoutGroup, LayoutStream, MediaService, StreamKind, ToolPaths};
use std::{path::Path, time::Instant};

#[test]
#[ignore]
fn bench_category_mix() {
    let clip = std::env::var("SHADOWLESS_BENCH_CLIP").expect("SHADOWLESS_BENCH_CLIP");
    let clip = Path::new(&clip);
    let service = MediaService::new(clip.parent().unwrap(), ToolPaths::default()).unwrap();
    let cancel = CancellationToken::new();
    let info = service.probe(clip, &cancel).unwrap();
    let audio: Vec<u32> = info.streams.iter().filter(|s| s.kind == StreamKind::Audio).map(|s| s.index).collect();
    // PC <- PC (other) + plain apps; Game, Chat, Music <- one stem each; Microphone <- mic.
    let [pc, mic, game, chat, music, rest @ ..] = audio.as_slice() else { panic!("need at least 5 audio streams") };
    let mut pc_inputs = vec![*pc];
    pc_inputs.extend(rest);
    let inputs = vec![pc_inputs, vec![*game], vec![*chat], vec![*music], vec![*mic]];
    let mut layout = AudioLayout { version: AudioLayout::RECORDING_CATEGORIES_VERSION, groups: Vec::new(), streams: Vec::new() };
    for (index, name) in ["PC", "Game", "Chat", "Music", "Microphone"].into_iter().enumerate() {
        let group = LayoutGroup::recording_category(name).unwrap();
        layout.streams.push(LayoutStream { audio_index: index as u32, group_id: group.id.clone(), sources: vec![] });
        layout.groups.push(group);
    }
    let size = std::fs::metadata(clip).unwrap().len();
    let started = Instant::now();
    let mut progress = Vec::new();
    service.mix_recording_categories_with_progress(clip, &info, &layout, &inputs, 160, &cancel, &mut |fraction| progress.push((started.elapsed().as_secs_f64(), fraction))).unwrap();
    println!("BENCH progress updates={} first={:?} last={:?}", progress.len(), progress.first(), progress.last());
    let elapsed = started.elapsed();
    println!("BENCH size_mb={} duration_s={:.0} mix_s={:.2} realtime_x={:.0}",
        size / 1_000_000, info.duration.as_secs_f64(), elapsed.as_secs_f64(), info.duration.as_secs_f64() / elapsed.as_secs_f64());
}
