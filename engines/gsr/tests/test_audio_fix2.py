"""Hardware-free regressions for the Phase B engine review."""
import json
from pathlib import Path
import signal
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class AudioFix2Tests(unittest.TestCase):
    def compile(self, directory, source, extra=(), libs=()):
        return compile_fixture(directory, source.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
                               ['libavformat', 'libavcodec', 'libavutil', 'libavfilter',
                                'libdrm', 'libpipewire-0.3', 'x11', 'xrandr', *libs], list(extra))

    def test_active_spool_cannot_be_reinitialized(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include "ENGINE_SOURCE/src/recorder/recorder.c"
int main(int argc, char **argv) {
    setenv("SHADOWLESS_AUDIO_SPOOL_DIR", argv[1], 1);
    gsr_recorder *recorder = calloc(1, sizeof(*recorder)); assert(recorder);
    recorder->dynamic_audio = true;
    recorder->settings.is_replaying = true;
    assert(recorder_begin_audio_spools(recorder));
    char original[PATH_MAX];
    strcpy(original, recorder->spool_directory);
    recorder->recording_origin_us = 123;
    assert(!recorder_begin_audio_spools(recorder));
    assert(!strcmp(original, recorder->spool_directory));
    assert(recorder->recording_origin_us == 123);
    free(recorder);
}
''', ['src/recorder/muxer.c', 'src/encoder/encoder.c', 'src/utils.c', 'src/log.c'])
            subprocess.run([executable, directory], check=True, cwd=directory, timeout=5)

    def test_fixed_track_parser_rejects_duplicate_and_mistyped_microphone(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include "recorder/audio_input.h"
#include "recorder/error.h"
#include <assert.h>
#include <stdlib.h>
int main(void) {
    setenv("SHADOWLESS_DYNAMIC_AUDIO", "1", 1);
    gsr_audio_devices devices = {.default_input = "mic", .default_output = "sound"};
    gsr_audio_input_tracks tracks;
    const char *args[67] = {"name:Microphone|default_input", "name:PC (other)|default_output"};
    assert(gsr_audio_input_tracks_parse(&tracks, args, 2, &devices) == GSR_ERROR_OK);
    gsr_audio_input_tracks_deinit(&tracks);
    args[1] = args[0];
    assert(gsr_audio_input_tracks_parse(&tracks, args, 2, &devices) != GSR_ERROR_OK);
    args[0] = "name:Microphone|app:Browser";
    assert(gsr_audio_input_tracks_parse(&tracks, args, 1, &devices) != GSR_ERROR_OK);
    args[0] = "name:Microphone|default_output";
    assert(gsr_audio_input_tracks_parse(&tracks, args, 1, &devices) != GSR_ERROR_OK);
    for(size_t i = 0; i < 67; ++i) args[i] = "default_output";
    assert(gsr_audio_input_tracks_parse(&tracks, args, 67, &devices) != GSR_ERROR_OK);
    unsetenv("SHADOWLESS_DYNAMIC_AUDIO");
    setenv("SHADOWLESS_MICROPHONE_SOURCE", "default_input", 1);
    args[0] = "name:Mixed|default_input|app:Browser";
    assert(gsr_audio_input_tracks_parse(&tracks, args, 1, &devices) != GSR_ERROR_OK);
}
''', ['src/recorder/audio_input.c', 'src/utils.c', 'src/log.c'])
            subprocess.run([executable], check=True, cwd=directory, timeout=5)

    def test_pending_manifest_survives_kill_and_open_enospc_fails_save(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <libavformat/avio.h>
static int fail_spool_open(AVIOContext **io, const char *path, int flags);
#define avio_open fail_spool_open
#include "ENGINE_SOURCE/src/recorder/recorder.c"
#undef avio_open
#include <signal.h>
static bool kill_before_open;
static int fail_spool_open(AVIOContext **io, const char *path, int flags) {
    if(kill_before_open)
        raise(SIGKILL);
    return AVERROR(ENOSPC);
}
int main(int argc, char **argv) {
    kill_before_open = argc > 2;
    setenv("SHADOWLESS_AUDIO_SPOOL_DIR", argv[1], 1);
    gsr_recorder *recorder = calloc(1, sizeof(*recorder)); assert(recorder);
    recorder->dynamic_audio = recorder->audio_started = recorder->settings.is_replaying = true;
    AVCodecContext *codec = avcodec_alloc_context3(NULL);
    assert(codec);
    codec->codec_type = AVMEDIA_TYPE_AUDIO; codec->codec_id = AV_CODEC_ID_PCM_S16LE;
    codec->sample_rate = 48000; codec->frame_size = 480;
    codec->time_base = (AVRational){1,48000};
    av_channel_layout_default(&codec->ch_layout, 2);
    gsr_audio_track track = {.codec_context = codec, .dynamic_source = true,
        .application_name = "Browser", .name = "App: Browser"};
    gsr_audio_track *tracks[] = {&track};
    recorder->audio_capture.tracks = tracks;
    recorder->audio_capture.num_tracks = 1;
    assert(recorder_begin_audio_spools(recorder));
    assert(recorder->spool_failed && !recorder->num_spools);
    assert(!recorder_finish_audio_spools(recorder, "base.mkv"));
    assert(!recorder->audio_finalizer);
    avcodec_free_context(&codec);
    free(recorder);
}
''', ['src/recorder/muxer.c', 'src/encoder/encoder.c', 'src/log.c'])
            root = Path(directory)
            killed = subprocess.run([executable, root, "kill"], cwd=directory, timeout=5)
            self.assertEqual(killed.returncode, -signal.SIGKILL)
            manifest, = root.glob("shadowless-audio-*/manifest.json")
            stem, = json.loads(manifest.read_text())["stems"]
            self.assertEqual((stem["app"], stem["state"]), ("Browser", "pending"))
            self.assertFalse((manifest.parent / stem["file"]).exists())
            failed = subprocess.run([executable, root], text=True, capture_output=True,
                                    cwd=directory, timeout=5, check=True)
            self.assertIn("shadowless-audio-finalize-failed", failed.stderr)

    def test_polled_finalizer_failure_reaches_global_stop(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include "ENGINE_SOURCE/src/recorder/recorder.c"
static unsigned callbacks;
static void stopped(const char *path, void *userdata) {
    assert(!path);
    ++callbacks;
}
static void *fail(void *arg) {
    gsr_audio_finalizer *job = arg;
    job->success = false;
    atomic_store(&job->finished, 1);
    return NULL;
}
int main(void) {
    gsr_recorder *recorder = calloc(1, sizeof(*recorder)); assert(recorder);
    recorder->callbacks.recording_stopped = stopped;
    gsr_audio_finalizer *job = calloc(1, sizeof(*job)); assert(job);
    recorder->audio_finalizer = job;
    assert(pthread_create(&job->thread, NULL, fail, job) == 0);
    while(!atomic_load(&job->finished)) av_usleep(1000);
    assert(!recorder_poll_audio_finalizer(recorder, false, true));
    assert(recorder_poll_audio_finalizer(recorder, true, true));
    assert(callbacks == 1 && recorder_terminal_result(recorder) == GSR_ERROR_CAPTURE_FAILED);
    free(recorder);
}
''')
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_overflow_requires_both_links_and_rejection_invalidates_a_pair(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#pragma GCC diagnostic ignored "-Wunused-variable"
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#include <assert.h>
int main(void) {
    gsr_pipewire_audio_node nodes[] = {
        {.id = 10, .name = "capture", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT},
        {.id = 20, .name = "Browser", .is_application = true}
    };
    gsr_pipewire_audio_port ports[] = {
        {.id = 11, .node_id = 10, .name = "input_FL"},
        {.id = 12, .node_id = 10, .name = "input_FR"},
        {.id = 21, .node_id = 20, .name = "output_FL"},
        {.id = 22, .node_id = 20, .name = "output_FR"}
    };
    gsr_pipewire_audio_link_state states[2] = {0};
    const double now = clock_get_monotonic_seconds();
    gsr_pipewire_audio_owned_link links[] = {
        {.output_port_id = 21, .input_port_id = 11, .state = &states[0], .attempted_at = now},
        {.output_port_id = 22, .input_port_id = 12, .state = &states[1], .attempted_at = now}
    };
    gsr_pipewire_audio self = {.stream_nodes = nodes, .num_stream_nodes = 2, .ports = ports,
        .num_ports = 2, .owned_links = links, .num_owned_links = 2, .num_active_stems = 64};
    gsr_pipewire_audio_requested_link request = {.active = true, .input_name = "capture", .route = GSR_DYNAMIC_AUDIO_ROUTE_REMAINDER};
    gsr_pipewire_audio_create_link(&self, &request); /* No output ports. */
    assert(self.num_overflow_apps == 0);
    self.num_ports = 4;
    owned_link_bound(&states[0], 40);
    owned_link_info(&states[0], &(struct pw_link_info){.state = PW_LINK_STATE_ACTIVE});
    gsr_pipewire_audio_create_link(&self, &request);
    assert(self.num_overflow_apps == 0);
    owned_link_bound(&states[1], 41);
    owned_link_error(&states[1], 1, -EACCES, "rejected");
    nodes[1].missing_route_since = now - 1;
    gsr_pipewire_audio_create_link(&self, &request);
    assert(self.num_overflow_apps == 0 && self.route_failures == 1);
    registry_event_global_remove(&self, 41);
    assert(self.num_owned_links == 1);
    states[1] = (gsr_pipewire_audio_link_state){0};
    self.num_owned_links = 2; /* The reissued request receives server confirmation. */
    owned_link_bound(&states[1], 42);
    owned_link_info(&states[1], &(struct pw_link_info){.state = PW_LINK_STATE_PAUSED});
    gsr_pipewire_audio_create_link(&self, &request);
    assert(self.num_overflow_apps == 1 && !strcmp(self.overflow_apps[0], "Browser"));
    free(self.overflow_apps[0]); free(self.overflow_apps);
}
''', ['src/utils.c', 'src/log.c'])
            result = subprocess.run([executable], text=True, capture_output=True, cwd=directory,
                                    timeout=5, check=True)
            self.assertIn('"reason":"route-unavailable"', result.stderr)
            self.assertEqual(result.stderr.count("shadowless-audio-overflow:"), 1)

    def test_default_monitor_switch_moves_the_running_device_stream(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <pulse/pulseaudio.h>
static pa_stream_state_t stream_state(const pa_stream *stream);
uint32_t stream_index(const pa_stream *stream);
pa_operation *move_stream(pa_context *ctx, uint32_t index, const char *source,
    pa_context_success_cb_t callback, void *userdata);
static void unref_operation(pa_operation *operation);
#define pa_stream_get_state stream_state
#define pa_stream_get_index stream_index
#define pa_context_move_source_output_by_name move_stream
#define pa_operation_unref unref_operation
#include "ENGINE_SOURCE/src/sound.c"
static pa_context_success_cb_t moved;
static void *move_data;
static unsigned moves;
double clock_get_monotonic_seconds(void) { return 10.0; }
static pa_stream_state_t stream_state(const pa_stream *stream) { assert(stream); return PA_STREAM_READY; }
uint32_t stream_index(const pa_stream *stream) { assert(stream); return 7; }
pa_operation *move_stream(pa_context *ctx, uint32_t index, const char *source,
    pa_context_success_cb_t callback, void *userdata) {
    assert(index == 7 && !strcmp(source, "headset.monitor"));
    moved = callback;
    move_data = userdata;
    ++moves;
    return (pa_operation *)1;
}
static void unref_operation(pa_operation *operation) { assert(operation); }
int main(void) {
    const pa_server_info updated = {.default_sink_name = "headset"};
    pa_handle handle = {.device_type = DEVICE_TYPE_DEFAULT_OUTPUT, .stream = (pa_stream *)1,
        .device_name = "speakers.monitor", .reconnect_mutex = PTHREAD_MUTEX_INITIALIZER};
    subscribe_update_default_devices(NULL, &updated, &handle);
    assert(moves == 1 && !handle.reconnect && !strcmp(handle.device_name, "headset.monitor"));
    moved(NULL, 1, move_data);
    assert(!handle.reconnect);
    moved(NULL, 0, move_data);
    char target[128];
    assert(pa_sound_device_should_reconnect(&handle, 10.0, target, sizeof(target)));
    assert(!strcmp(target, "headset.monitor"));

    handle.device_type = DEVICE_TYPE_STANDARD;
    strcpy(handle.device_name, "speakers.monitor");
    subscribe_update_default_devices(NULL, &updated, &handle);
    assert(moves == 1 && !strcmp(handle.device_name, "speakers.monitor"));
}
''', ['src/log.c'], libs=['libpulse'])
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_stalled_pulse_poll_reaches_deadline_without_blocking(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <pulse/mainloop.h>
static int fake_iterate(pa_mainloop *loop, int block, int *retval);
#define pa_mainloop_iterate fake_iterate
#include "ENGINE_SOURCE/src/sound.c"
#undef pa_mainloop_iterate
static double now;
double clock_get_monotonic_seconds(void) { return now; }
static int fake_iterate(pa_mainloop *loop, int block, int *retval) {
    assert(!block);
    now += 0.25;
    return 0;
}
int main(void) {
    int polls = 0;
    while(pulse_poll_until(NULL, 1.0)) ++polls;
    assert(polls == 4 && now == 1.0);
}
''', libs=['libpulse'])
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_dynamic_ram_keeps_bounded_decodable_gop_during_video_stall(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include "replay_buffer/replay_buffer_ram.h"
#include <assert.h>
int main(void) {
    gsr_replay_buffer *replay = gsr_replay_buffer_ram_create(6);
    gsr_replay_buffer_ram *ram = (gsr_replay_buffer_ram*)replay;
    ram->max_duration = 2.0;
    uint8_t data = 1;
    AVPacket packet = {.data = &data, .size = 1, .stream_index = 0, .flags = AV_PKT_FLAG_KEY};
    assert(gsr_replay_buffer_append(replay, &packet, 1.0));
    packet.stream_index = 1;
    for(int i = 0; i < 10; ++i)
        assert(gsr_replay_buffer_append(replay, &packet, 3.0 + i));
    assert(ram->num_packets == 6);
    gsr_replay_buffer_iterator key = gsr_replay_buffer_find_keyframe(replay, (gsr_replay_buffer_iterator){4,0}, 0, false);
    assert(key.packet_index == 0);
    packet.stream_index = 0;
    packet.pts = 20;
    assert(gsr_replay_buffer_append(replay, &packet, 20.0));
    assert(ram->num_packets == 1);
    key = gsr_replay_buffer_find_keyframe(replay, (gsr_replay_buffer_iterator){0,0}, 0, false);
    assert(gsr_replay_buffer_iterator_get_packet(replay, key)->pts == 20);
    gsr_replay_buffer_destroy(replay);
}
''', ['src/replay_buffer/replay_buffer_ram.c', 'src/replay_buffer/replay_buffer.c', 'src/utils.c'])
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_remux_rejects_short_stems_and_journals_both_sides_of_replace(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            executable = self.compile(directory, r'''
#include <stdio.h>
static int inspect_rename(const char *source, const char *dest);
#define rename inspect_rename
#include "ENGINE_SOURCE/src/recorder/muxer.c"
#undef rename
#include <assert.h>
#include <signal.h>
static const char *fault;
static int inspect_rename(const char *source, const char *dest) {
    if(!strstr(source, ".dynamic-"))
        return rename(source, dest);
    if(!strcmp(fault, "before")) raise(SIGKILL);
    if(!strcmp(fault, "enospc")) { errno = ENOSPC; return -1; }
    const int result = rename(source, dest);
    if(result == 0 && !strcmp(fault, "after")) raise(SIGKILL);
    return result;
}
int main(int argc, char **argv) {
    fault = argv[4];
    struct stat identity;
    assert(lstat(argv[1], &identity) == 0);
    const int64_t first[] = {0};
    const char *paths[] = {argv[2]}, *names[] = {"App: Browser"};
    const gsr_recorder_settings settings = {.exclude_metadata = true, .ffmpeg_opts = "use_editlist=1"};
    const gsr_audio_spool_commit commit = {.directory = argv[3], .format_name = "mp4",
        .base_identity = &identity, .settings = &settings, .first_audio_us = first, .end_us = 2000000};
    const size_t count = strcmp(fault, "zero") == 0 ? 0 : 1;
    const bool success = gsr_audio_spools_commit(argv[1], paths, names, count, 0, &commit);
    assert(success == (!strcmp(fault, "ok") || !strcmp(fault, "zero")));
}
''', ['src/log.c'])
            chapters = root / "meta.txt"
            chapters.write_text(";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Test chapter\n")
            original = root / "original.mp4"
            ffmpeg = ["ffmpeg", "-nostdin", "-v", "error"]
            subprocess.run([*ffmpeg, "-f", "lavfi", "-i", "color=size=32x32:rate=25:duration=2.15",
                            "-f", "ffmetadata", "-i", chapters, "-map_metadata", "1", "-map_chapters", "1",
                            "-c:v", "mpeg4", "-bf", "0", "-threads", "1", original],
                           cwd=root, timeout=10, check=True)
            for duration in ("0.2", "2.15"):
                subprocess.run([*ffmpeg, "-f", "lavfi", "-i",
                                f"sine=frequency=440:sample_rate=48000:duration={duration}",
                                "-c:a", "aac", "-threads", "1", root / f"audio-{duration}.mkv"],
                               cwd=root, timeout=10, check=True)
            for fault in ("short", "enospc", "before", "after", "ok", "zero"):
                with self.subTest(fault=fault):
                    work = root / fault
                    work.mkdir()
                    # Explicit MP4 output with a mismatched extension.
                    base = work / "base.mkv"
                    base.write_bytes(original.read_bytes())
                    base.chmod(0o640)
                    inode = base.stat().st_ino
                    stem = root / ("audio-0.2.mkv" if fault == "short" else "audio-2.15.mkv")
                    proc = subprocess.run([executable, base, stem, work, fault], cwd=root,
                                          timeout=10, text=True, capture_output=True)
                    self.assertEqual(proc.returncode, -signal.SIGKILL if fault in ("before", "after") else 0,
                                     proc.stderr)
                    self.assertTrue(stem.exists())
                    journal = json.loads((work / "commit.json").read_text())
                    self.assertEqual(journal["base_ino"], inode)
                    self.assertEqual(journal["end_us"], 2000000)
                    expected = "writing" if fault == "short" else "committed" if fault in ("ok", "zero") else "prepared"
                    self.assertEqual(journal["state"], expected)
                    if fault in ("short", "enospc", "before"):
                        self.assertEqual(base.read_bytes(), original.read_bytes())
                        if fault != "short":
                            self.assertEqual(Path(journal["stage"]).stat().st_ino, journal["stage_ino"])
                    else:
                        self.assertEqual(base.stat().st_ino, journal["stage_ino"])
                        self.assertEqual(base.stat().st_mode & 0o777, 0o640)
                        probe = json.loads(subprocess.check_output(["ffprobe", "-v", "error", "-show_format",
                            "-show_streams", "-show_chapters", "-show_packets", "-of", "json", base], cwd=root, timeout=5))
                        self.assertIn("mp4", probe["format"]["format_name"])
                        self.assertEqual(probe["chapters"][0]["tags"]["title"], "Test chapter")
                        av_indices = {stream["index"] for stream in probe["streams"]
                                      if stream["codec_type"] in ("video", "audio")}
                        self.assertLess(max(float(packet["pts_time"]) for packet in probe["packets"]
                                            if packet["stream_index"] in av_indices), 2.0)
                        audio = [stream for stream in probe["streams"] if stream["codec_type"] == "audio"]
                        self.assertEqual(len(audio), fault != "zero")
                        if audio:
                            self.assertNotIn("App: Browser", audio[0].get("tags", {}).values())

    def test_replay_save_loop_drops_pre_origin_audio_and_fails_on_missing_mapping(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <libavformat/avformat.h>
static int write_packet(AVFormatContext *format, AVPacket *packet);
#define av_write_frame write_packet
#include "ENGINE_SOURCE/src/recorder/replay_save.c"
#undef av_write_frame
#include "replay_buffer/replay_buffer_ram.h"
#include <assert.h>
static int writes;
static int write_packet(AVFormatContext *format, AVPacket *packet) {
    assert((writes == 0 && packet->stream_index == 0 && packet->pts == 0) ||
           (writes == 1 && packet->stream_index == 1 && packet->pts == 10));
    ++writes;
    return 0;
}
bool gsr_recording_output_stop(gsr_recording_output *output) { return true; }
const char *gsr_av_error_to_string(int error) { return "write error"; }
void gsr_av_format_context_mark_packet_written(AVFormatContext *format) {}
gsr_recording_audio_stream *gsr_recording_output_get_audio_stream_by_index(gsr_recording_output *output, int index) {
    return index == 1 ? output->audio_streams : NULL;
}
static void run(bool missing) {
    gsr_encoder encoder = {.dynamic_audio = true, .replay_mutex = PTHREAD_MUTEX_INITIALIZER};
    AVCodecContext codec = {.time_base = {1, 1000}};
    gsr_audio_track track = {.codec_context = &codec};
    AVStream video_stream = {.time_base = {1, 1000}, .index = 0};
    AVStream audio_stream = {.time_base = {1, 1000}, .index = 1};
    gsr_recording_audio_stream audio = {.stream = &audio_stream, .audio_track = &track};
    gsr_replay_save save = {.encoder = &encoder, .video_stream_index = 0,
        .video_codec_context = &codec, .video_pts_offset = 2000,
        .cloned_replay_buffer = gsr_replay_buffer_ram_create(8),
        .recording_output = {.video_stream = &video_stream, .audio_streams = &audio}};
    save.audio_pts_offsets = calloc(1, sizeof(*save.audio_pts_offsets));
    assert(save.audio_pts_offsets);
    save.num_audio_pts_offsets = 1;
    save.audio_pts_offsets[0] = (gsr_audio_pts_offset){.stream_index = 1, .pts_offset = 2000};
    uint8_t data = 1;
    AVPacket packet = {.data = &data, .size = 1, .pts = 2000, .dts = 2000};
    assert(gsr_replay_buffer_append(save.cloned_replay_buffer, &packet, 1.0));
    packet.stream_index = 1;
    packet.pts = packet.dts = 1990; packet.duration = 20;
    assert(gsr_replay_buffer_append(save.cloned_replay_buffer, &packet, 1.1));
    packet.pts = packet.dts = 2010;
    packet.stream_index = missing ? 9 : 1;
    assert(gsr_replay_buffer_append(save.cloned_replay_buffer, &packet, 1.2));
    writes = 0;
    replay_save_thread(&save);
    assert(save.success == !missing && writes == (missing ? 1 : 2));
    pthread_mutex_destroy(&encoder.replay_mutex);
}
int main(void) { run(false); run(true); }
''', ['src/replay_buffer/replay_buffer_ram.c', 'src/replay_buffer/replay_buffer.c',
      'src/utils.c', 'src/log.c'])
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_choices_keep_last_valid_snapshot_and_match_case_insensitively(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#define GSR_APP_AUDIO
#include "ENGINE_SOURCE/src/recorder/recorder.c"
static void write_choices(const char *path, const char *data) {
    FILE *out = fopen(path, "wb"); assert(out);
    assert(fputs(data, out) >= 0 && fclose(out) == 0);
}
void gsr_pipewire_audio_set_app_choices(gsr_pipewire_audio *self, char *choices,
        bool (*app_excluded)(char *, const char *)) { assert(0); }
int main(int argc, char **argv) {
    setenv("SHADOWLESS_AUDIO_APPS_FILE", argv[1], 1);
    unsetenv("SHADOWLESS_GAME_AUDIO_APP");
    gsr_recorder *recorder = calloc(1, sizeof(*recorder)); assert(recorder);
    gsr_audio_track track = {.application_name = "Browser", .pts = 1234, .stream_index = 7};
    write_choices(argv[1], "{\"BROWSER\":{\"included\":false,\"game\":true}}");
    recorder_refresh_app_choices(recorder);
    recorder_apply_app_choice(&track, recorder->app_choices);
    assert(atomic_load(&track.game) && !track.included && !strcmp(track.name, "Game (off): Browser"));
    write_choices(argv[1], "{\"browser\":{\"included\":true,\"game\":false},\"bad\":{");
    recorder_refresh_app_choices(recorder);
    recorder_apply_app_choice(&track, recorder->app_choices);
    assert(atomic_load(&track.game) && !track.included);
    assert(unlink(argv[1]) == 0);
    recorder_refresh_app_choices(recorder);
    recorder_apply_app_choice(&track, recorder->app_choices);
    assert(atomic_load(&track.game) && !track.included);
    write_choices(argv[1], "{}");
    recorder_refresh_app_choices(recorder);
    recorder_apply_app_choice(&track, recorder->app_choices);
    assert(!atomic_load(&track.game) && track.included && track.pts == 1234 && track.stream_index == 7);
    free(recorder->app_choices);
    free(recorder);
}
''', ['src/json.c'])
            subprocess.run([executable, Path(directory) / "choices.json"], cwd=directory,
                           timeout=5, check=True)

    def test_gain_reader_does_not_hold_capture_mutex_during_stalled_open(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <fcntl.h>
static int stall_open(const char *path, int flags, ...);
#define open stall_open
#include "ENGINE_SOURCE/src/recorder/audio_capture.c"
#undef open
#include <assert.h>
static atomic_bool opening, release_open;
static int stall_open(const char *path, int flags, ...) {
    atomic_store(&opening, true);
    while(!atomic_load(&release_open)) av_usleep(1000);
    return open(path, flags);
}
int main(int argc, char **argv) {
    gsr_audio_gain_reader *reader = start_gain_reader(argv[1]); assert(reader);
    while(!atomic_load(&opening)) av_usleep(1000);
    assert(pthread_mutex_trylock(&reader->mutex) == 0);
    assert(reader->gains.system == 1);
    pthread_mutex_unlock(&reader->mutex);
    atomic_store(&release_open, true);
    for(;;) {
        pthread_mutex_lock(&reader->mutex);
        const bool updated = reader->gains.system == 0.25;
        pthread_mutex_unlock(&reader->mutex);
        if(updated) break;
        av_usleep(1000);
    }
    atomic_store(&reader->stopped, true);
    while(atomic_load(&reader->references) != 1) av_usleep(1000);
    release_gain_reader(reader);
}
''', libs=['libswresample'])
            levels = Path(directory) / "levels"
            levels.write_text("0.25 2 0.5 0.75\n")
            subprocess.run([executable, levels], cwd=directory, timeout=5, check=True)

    def test_pipewire_sync_rejects_stalled_core_and_checks_completion(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <pipewire/pipewire.h>
#include <assert.h>
static int fake_wait(struct pw_thread_loop *loop, const struct timespec *deadline);
static int fake_sync(struct pw_core *core, uint32_t id, int sequence);
#undef pw_core_sync
#define pw_core_sync fake_sync
#define pw_thread_loop_timed_wait_full fake_wait
#pragma GCC diagnostic ignored "-Wunused-variable"
#include "ENGINE_SOURCE/src/pipewire_audio.c"
static gsr_pipewire_audio *fixture;
static int waits, syncs;
static bool ack;
static int fake_sync(struct pw_core *core, uint32_t id, int sequence) {
    ++syncs;
    assert(id == PW_ID_CORE);
    return sequence + 1;
}
static int fake_wait(struct pw_thread_loop *loop, const struct timespec *deadline) {
    assert(deadline->tv_sec == 1);
    if(++waits % 2 == 1)
        return 0; /* A signal for a different sequence. */
    if(!ack)
        return -ETIMEDOUT;
    fixture->core_sync_done = true;
    return 0;
}
int main(void) {
    gsr_pipewire_audio router = {.core = (struct pw_core*)1};
    fixture = &router;
    const struct timespec deadline = {.tv_sec = 1};
    assert(!pipewire_sync(&router, &deadline));
    assert(waits == 2 && syncs == 1);
    ack = true;
    assert(pipewire_sync(&router, &deadline));
    assert(waits == 4 && syncs == 2);
    router.core_failed = true;
    assert(!pipewire_sync(&router, &deadline));
    assert(waits == 4 && syncs == 2);
}
''')
            subprocess.run([executable], cwd=directory, timeout=5, check=True)
