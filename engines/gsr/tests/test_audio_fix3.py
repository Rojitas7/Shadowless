"""Dynamic audio contract v1 acceptance without a recorder or audio server."""
import json
from pathlib import Path
import signal
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture

LIBRARIES = ['libavformat', 'libavcodec', 'libavutil', 'libavfilter', 'libdrm',
             'libpipewire-0.3', 'libpulse', 'x11', 'xrandr']


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class AudioFix3Tests(unittest.TestCase):
    def compile(self, directory, source, *extra):
        return compile_fixture(directory, source.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
                               LIBRARIES, list(extra))

    def test_ready_modes(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#define GSR_APP_AUDIO
#include "ENGINE_SOURCE/src/recorder/recorder.c"
static bool router_alive = true;
bool gsr_pipewire_audio_router_alive(gsr_pipewire_audio *router) { return router_alive; }
int main(int argc, char **argv) {
    gsr_recorder *r = calloc(1, sizeof(*r)); assert(r);
    setenv("SHADOWLESS_AUDIO_SPOOL_DIR", argv[1], 1);
    assert(recorder_report_audio_ready(r)); /* stock */
    r->dynamic_audio = true;
    r->settings.is_replaying = true;
    assert(recorder_report_audio_ready(r)); /* replay, zero apps */
    gsr_audio_track app = {.application_name = "Browser", .dynamic_source = true};
    gsr_audio_track *tracks[] = {&app};
    r->audio_capture.tracks = tracks;
    r->audio_capture.num_tracks = 1;
    assert(recorder_report_audio_ready(r)); /* replay with a registered application */
    router_alive = false;
    assert(!recorder_report_audio_ready(r));
    router_alive = true;
    r->settings.replay_recording_directory = "/tmp";
    assert(recorder_report_audio_ready(r)); /* replay with record-on enabled */
    r->settings.is_replaying = false;
    r->spooling = true;
    strcpy(r->manifest_base, "/tmp/base.mkv");
    strcpy(r->spool_directory, "/tmp/test-root/shadowless-audio-123abc");
    assert(recorder_report_audio_ready(r));
    r->spool_failed = true;
    assert(!recorder_report_audio_ready(r));
    free(r);
}
''', 'src/log.c', 'src/utils.c')
            proc = subprocess.run([executable, directory], cwd=directory, capture_output=True, text=True,
                                  timeout=5, check=True)
            prefix = "gsr info: shadowless-engine-contract: shadowless-audio-ready: "
            rows = [json.loads(line.removeprefix(prefix)) for line in proc.stderr.splitlines()
                    if line.startswith(prefix)]
            self.assertEqual(rows, [
                {"mode": "replay", "spool": directory},
                {"mode": "replay", "spool": directory},
                {"mode": "both", "spool": directory},
                {"mode": "recording", "spool": "/tmp/test-root/shadowless-audio-123abc"},
            ])

    def test_pause_generation_and_media_time(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include "recorder/recording_clock.h"
#include <assert.h>
static double now;
double clock_get_monotonic_seconds(void) { return now; }
int main(void) {
    now = 100;
    gsr_recording_clock *clock = gsr_recording_clock_create();
    const gsr_recording_clock_snapshot before = gsr_recording_clock_sample(clock);
    assert(!before.paused && before.time == 100);
    now = 101;
    gsr_recording_clock_set_paused(clock, true);
    now = 201;
    const gsr_recording_clock_snapshot paused = gsr_recording_clock_sample(clock);
    assert(paused.paused && paused.time == 101 && paused.generation != before.generation);
    gsr_recording_clock_set_paused(clock, false);
    const gsr_recording_clock_snapshot resumed = gsr_recording_clock_sample(clock);
    assert(!resumed.paused && resumed.time == 101 && resumed.generation != before.generation);
    now = 202;
    assert(gsr_recording_clock_sample(clock).time == 102);
    gsr_recording_clock_destroy(clock);
}
''', 'src/recorder/recording_clock.c', 'src/log.c')
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_recording_publish_kill_points_and_inventory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            executable = self.compile(directory, r'''
#include <stdio.h>
#include <unistd.h>
#include <signal.h>
#include <string.h>
static int test_rename(const char *, const char *);
static int test_unlink(const char *);
#define rename test_rename
#define unlink test_unlink
#include "ENGINE_SOURCE/src/recorder/muxer.c"
#undef rename
#undef unlink
#include <assert.h>

static const char *fault, *base;
static int journal_updates;
static int test_rename(const char *from, const char *to) {
    const char *name = strrchr(to, '/');
    if(!strcmp(to, base) && !strcmp(fault, "staged"))
        raise(SIGKILL);
    if(name && !strcmp(name, "/commit.json")) {
        ++journal_updates;
        if(journal_updates == 3 && !strcmp(fault, "stage-writing"))
            raise(SIGKILL);
    }
    const int result = rename(from, to);
    if(result == 0 &&
            ((!strcmp(to, base) && !strcmp(fault, "replaced")) ||
            (name && !strcmp(name, "/commit.json") && journal_updates == 1 && !strcmp(fault, "reserved")) ||
            (name && !strcmp(name, "/commit.json") && journal_updates == 4 && !strcmp(fault, "published")) ||
            (name && !strcmp(name, "/manifest.json") && !strcmp(fault, "receipt"))))
        raise(SIGKILL);
    return result;
}

static int test_unlink(const char *path) {
    const int result = unlink(path);
    if(result == 0 && strstr(path, "/commit.json") && !strcmp(fault, "cleaned"))
        raise(SIGKILL);
    return result;
}

int main(int argc, char **argv) {
    base = argv[1];
    fault = argv[4];
    struct stat original;
    assert(lstat(base, &original) == 0);
    const int64_t first[] = {0};
    gsr_audio_inventory inventory = {0};
    gsr_audio_inventory_add(&inventory, 1, "App: Browser", argv[2]);
    gsr_audio_spool_commit commit = {.directory = argv[3], .format_name = "matroska",
        .base_identity = &original, .first_audio_us = first, .end_us = 2000000,
        .clean_on_publish = true, .inventory = &inventory};
    if(!strcmp(fault, "resume")) {
        original.st_ino = strtoull(argv[6], NULL, 10);
        struct stat staged = original;
        staged.st_ino = strtoull(argv[7], NULL, 10);
        assert(spool_publish_stage(&commit, base, argv[5], &staged, commit.end_us));
        return 0;
    }
    const char *paths[] = {argv[2]}, *names[] = {"App: Browser"};
    const bool success = gsr_audio_spools_commit(base, paths, names, 1, 0, &commit);
    assert(gsr_audio_inventory_report(&inventory, base, 2, false, success ? NULL : "incomplete-capture"));
    assert(success == !strcmp(fault, "ok"));
}
''', 'src/log.c')
            ffmpeg = ["ffmpeg", "-nostdin", "-v", "error"]
            video = root / "video.mkv"
            subprocess.run([*ffmpeg, "-f", "lavfi", "-i", "color=size=32x32:rate=25:duration=2.15",
                            "-c:v", "mpeg4", "-bf", "0", "-threads", "1", video], cwd=root, timeout=10, check=True)
            for length in ("0.2", "2.15"):
                subprocess.run([*ffmpeg, "-f", "lavfi", "-i", f"sine=sample_rate=48000:duration={length}",
                                "-c:a", "aac", "-threads", "1", root / f"audio-{length}.mkv"],
                               cwd=root, timeout=10, check=True)
            for fault in ("reserved", "stage-writing", "staged", "replaced", "published", "receipt", "cleaned", "short", "ok"):
                with self.subTest(fault=fault):
                    work = root / fault
                    spool = work / "shadowless-audio-test"
                    spool.mkdir(parents=True)
                    base, stem = work / "base.mkv", spool / "0.mkv"
                    base.write_bytes(video.read_bytes())
                    stem.write_bytes((root / ("audio-0.2.mkv" if fault == "short" else "audio-2.15.mkv")).read_bytes())
                    original = base.stat().st_ino
                    manifest = spool / "manifest.json"
                    manifest.write_text(json.dumps({"version": 1, "base": str(base), "stems": []}) + "\n")
                    result = subprocess.run([executable, base, stem, spool, fault], cwd=root,
                                            capture_output=True, text=True, timeout=10)
                    fs_journal = spool / "commit.json"
                    if fault in ("short", "ok"):
                        self.assertEqual(result.returncode, 0, result.stderr)
                        event = next(json.loads(line.split("recording-result: ", 1)[1])
                                     for line in result.stderr.splitlines()
                                     if "shadowless-audio-recording-result: " in line)
                        self.assertEqual(event["path"], str(base))
                        self.assertEqual(event["success"], fault == "ok")
                        row, = event["stems"]
                        self.assertEqual((row["index"], row["title"], row["spool"]), (1, "App: Browser", str(stem)))
                        self.assertGreater(row["packets"], 0)
                        if fault == "short":
                            self.assertEqual(row["reason"], "packet-coverage")
                            self.assertEqual(base.stat().st_ino, original)
                            continue
                        self.assertGreater(row["duration_us"], 1_750_000)
                    else:
                        self.assertEqual(result.returncode, -signal.SIGKILL, result.stderr)
                    if fault in ("reserved", "stage-writing", "staged", "replaced", "published", "receipt"):
                        journal = json.loads(fs_journal.read_text())
                        self.assertEqual(journal["state"], {
                            "reserved": "writing", "stage-writing": "writing",
                            "staged": "staged", "replaced": "staged",
                            "published": "published", "receipt": "published",
                        }[fault])
                        self.assertEqual(journal["base_ino"], original)
                        if fault in ("reserved", "stage-writing"):
                            self.assertEqual(base.stat().st_ino, original)
                            self.assertEqual(Path(journal["stage"]).exists(), fault == "stage-writing")
                            continue
                        stage = journal["stage"]
                        staged = journal["stage_ino"]
                    else:
                        staged = base.stat().st_ino
                        stage = str(base) + ".dynamic-" + spool.name
                    self.assertNotEqual(staged, original)
                    for _ in range(2):
                        subprocess.run([executable, base, stem, spool, "resume", stage, str(original), str(staged)],
                                       cwd=root, capture_output=True, timeout=10, check=True)
                        self.assertEqual(base.stat().st_ino, staged)
                        self.assertEqual(json.loads(manifest.read_text())["published_ino"], staged)
                        self.assertEqual({path.name for path in spool.iterdir()}, {"0.mkv", "manifest.json"})
                        self.assertFalse(Path(stage).exists())

    def test_replay_rejects_missing_and_truncated_audio_and_reports_inventory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            executable = self.compile(directory, r'''
#include "ENGINE_SOURCE/src/recorder/replay_save.c"
int main(int argc, char **argv) {
    gsr_audio_inventory inventory = {0};
    gsr_audio_inventory_row *stem = gsr_audio_inventory_add(&inventory, 1, "App: \"Browser\"", NULL);
    gsr_replay_save save = {.inventory = &inventory, .output_streams = 2,
        .video_stats = {.packets = 25, .end_us = 1000000}};
    strcpy(save.output_filepath, argv[1]);
    assert(!replay_inventory_complete(&save));
    assert(!strcmp(stem->reason, "missing-packets"));
    assert(gsr_audio_inventory_report(&inventory, NULL, 0, true, "incomplete-replay"));
    stem->reason = NULL;
    stem->stats = (gsr_audio_packet_stats){.packets = strtoull(argv[2], NULL, 10), .end_us = 500000};
    assert(!replay_inventory_complete(&save));
    assert(!strcmp(stem->reason, "packet-coverage"));
    stem->reason = NULL;
    stem->stats.end_us = 1000000;
    assert(replay_inventory_complete(&save));
    ++stem->stats.packets;
    assert(!replay_validate_file(&save));
    assert(!strcmp(stem->reason, "muxed-packet-mismatch"));
    stem->reason = NULL;
    stem->stats = (gsr_audio_packet_stats){.packets = strtoull(argv[2], NULL, 10), .end_us = 1000000};
    ++save.video_stats.packets;
    assert(!replay_validate_file(&save));
    --save.video_stats.packets;
    stem->stats = (gsr_audio_packet_stats){.packets = strtoull(argv[2], NULL, 10),
        .first_us = 500000, .end_us = 1500000};
    assert(!replay_validate_file(&save));
    assert(!strcmp(stem->reason, "muxed-packet-coverage"));
    stem->reason = NULL;
    stem->stats.first_us = 0;
    stem->stats.end_us = 1000000;
    save.video_stats.first_us = 500000;
    save.video_stats.end_us = 1500000;
    assert(!replay_validate_file(&save));
    save.video_stats.first_us = 0;
    save.video_stats.end_us = 1000000;
    assert(replay_validate_file(&save));
    assert(gsr_audio_inventory_report(&inventory, argv[1], 2, true, NULL));
    gsr_audio_inventory_omit(&inventory, "Game", "route-unavailable");
    assert(replay_inventory_complete(&save));
    gsr_audio_inventory_omit(&inventory, "PipeWire routes", "router-disconnected");
    assert(!replay_inventory_complete(&save));
    assert(gsr_audio_inventory_report(&inventory, argv[1], 2, true, "incomplete-replay"));
}
''', 'src/log.c')
            replay = root / "replay.mkv"
            subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
                            "color=size=32x32:rate=25:duration=1", "-f", "lavfi", "-i",
                            "sine=sample_rate=48000:duration=1", "-c:v", "mpeg4", "-c:a", "aac",
                            "-threads", "1", replay], check=True, cwd=root, timeout=10)
            packets = subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "a:0",
                                               "-count_packets", "-show_entries", "stream=nb_read_packets",
                                               "-of", "csv=p=0", replay], cwd=root, timeout=5, text=True).strip()
            result = subprocess.run([executable, replay, packets], cwd=root, capture_output=True,
                                    text=True, timeout=5, check=True)
            rows = [json.loads(line.split("replay-finalized: ", 1)[1]) for line in result.stderr.splitlines()
                    if "shadowless-audio-replay-finalized: " in line]
            self.assertEqual([row["success"] for row in rows], [False, True, False])
            self.assertEqual(rows[0]["stems"][0]["reason"], "missing-packets")
            self.assertEqual(rows[1]["stems"][0]["packets"], int(packets))
            self.assertEqual(rows[1]["stems"][0]["title"], 'App: "Browser"')
            self.assertIsNone(rows[1]["stems"][0]["spool"])
            self.assertEqual(rows[2]["omitted"], [
                {"title": "Game", "reason": "route-unavailable"},
                {"title": "PipeWire routes", "reason": "router-disconnected"},
            ])

    def test_output_destinations_detach_as_a_group(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include "ENGINE_SOURCE/src/encoder/encoder.c"
#include <assert.h>
int main(void) {
    gsr_encoder encoder = {.file_write_mutex = PTHREAD_MUTEX_INITIALIZER, .num_recording_destinations = 4,
        .recording_destinations = {{.id = 1}, {.id = 2, .write_failed = true}, {.id = 3}, {.id = 4}}};
    const size_t output[] = {1, 2, 4};
    assert(!gsr_encoder_remove_recording_destinations(&encoder, output, 3));
    assert(encoder.num_recording_destinations == 1);
    assert(encoder.recording_destinations[0].id == 3);
    assert(gsr_encoder_remove_recording_destination(&encoder, 3));
    pthread_mutex_destroy(&encoder.file_write_mutex);
}
''')
            subprocess.run([executable], cwd=directory, timeout=5, check=True)

    def test_replay_startup_cleans_staging_and_publication_preserves_replacement(self):
        self.check_replay_publication((("early", None), ("thread", None), ("header", "replacement"),
                                       ("replacement", "replacement"), ("success", "muxed")))

    def test_replay_validation_failure_leaves_no_final_file(self):
        self.check_replay_publication((("validation", None),))

    def test_replay_route_rejection_precedes_publication(self):
        self.check_replay_publication((("route", None), ("route-fatal", None), ("route-history", None), ("route-clean", None)))

    def check_replay_publication(self, modes):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#define GSR_APP_AUDIO
#include "ENGINE_SOURCE/src/recorder/recorder.c"
#include <pthread.h>
static int start_worker(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
#define pthread_create start_worker
#include "ENGINE_SOURCE/src/recorder/replay_save.c"
#undef pthread_create
#include "replay_buffer/replay_buffer_ram.h"
#include <errno.h>
#include <sys/stat.h>

static char destination[PATH_MAX];
static const char *mode;
static const char *sample;
static int route_checks;
static bool visible_at_route_check;
static int saved_calls;
static AVFormatContext format = {.nb_streams = 1};
static AVStream stream = {.time_base = {1, 1000}};
uint64_t gsr_pipewire_audio_describe_replay_route_failures(gsr_pipewire_audio *router,
        double start, double end, gsr_pipewire_audio_route_failure_cb failure, void *userdata) {
    assert(start == 1 && end == 1);
    ++route_checks;
    visible_at_route_check = access(destination, F_OK) == 0;
    if(!strcmp(mode, "route"))
        failure("Browser", "route-unavailable", userdata);
    else if(!strcmp(mode, "route-fatal")) {
        failure("Browser", "route-unavailable", userdata);
        failure("PipeWire routes", "router-disconnected", userdata);
    } else if(!strcmp(mode, "route-history"))
        failure("PipeWire route history", "route-unavailable", userdata);
    return 0;
}
static void saved(const char *path, const char *error, void *userdata) {
    ++saved_calls;
    if(!strcmp(mode, "route-clean") || !strcmp(mode, "route")) {
        assert(path && !strcmp(path, destination) && access(path, F_OK) == 0 && !error);
    } else {
        assert(!path && error);
        if(!strcmp(mode, "route-fatal"))
            assert(!strcmp(error, "Replay audio is incomplete: PipeWire routes (router-disconnected)"));
        else if(!strcmp(mode, "route-history"))
            assert(!strcmp(error, "Replay audio is incomplete: PipeWire route history (route-unavailable)"));
    }
}
static int start_worker(pthread_t *thread, const pthread_attr_t *attr, void *(*work)(void *), void *arg) {
    if(!strcmp(mode, "thread"))
        return EAGAIN;
    work(arg);
    return 0;
}
bool gsr_create_new_recording_filepath_from_timestamp(char *path, size_t size, const char *dir,
        const char *prefix, const char *extension, bool date_folders) {
    return snprintf(path, size, "%s", destination) < (int)size;
}
bool gsr_recording_output_start(gsr_recording_output *out, const char *path, const gsr_recorder_settings *settings,
        AVCodecContext *codec, const gsr_audio_capture *audio, bool hdr, gsr_video_sources *sources) {
    if(!strcmp(mode, "early")) {
        strcpy(out->error, "Could not open replay output: Permission denied");
        return false;
    }
    if(!strcmp(mode, "replacement") || !strcmp(mode, "header")) {
        FILE *replacement = fopen(destination, "w");
        assert(replacement && fputs("replacement", replacement) >= 0 && fclose(replacement) == 0);
    }
    if(!strncmp(mode, "route", 5)) {
        assert(rename(sample, path) == 0);
    } else {
        FILE *muxed = fopen(path, "w");
        assert(muxed && fputs("muxed", muxed) >= 0 && fclose(muxed) == 0);
    }
    out->av_format_context = &format;
    out->video_stream = &stream;
    return strcmp(mode, "header") != 0;
}
bool gsr_recording_output_stop(gsr_recording_output *out) { return true; }
int av_write_frame(AVFormatContext *context, AVPacket *packet) { return 0; }
void gsr_av_format_context_mark_packet_written(AVFormatContext *context) {}
const char *gsr_av_error_to_string(int code) { return "error"; }
gsr_recording_audio_stream *gsr_recording_output_get_audio_stream_by_index(gsr_recording_output *out, int index) {
    return NULL;
}
int main(int argc, char **argv) {
    mode = argv[2];
    sample = argv[3];
    snprintf(destination, sizeof(destination), "%s/Replay.mkv", argv[1]);
    gsr_encoder encoder = {.dynamic_audio = true, .replay_mutex = PTHREAD_MUTEX_INITIALIZER,
        .replay_buffer = gsr_replay_buffer_ram_create(4)};
    const uint8_t data = 1;
    const AVPacket packet = {.data = (uint8_t*)&data, .size = 1, .flags = AV_PKT_FLAG_KEY, .duration = 1000};
    assert(gsr_replay_buffer_append(encoder.replay_buffer, &packet, 1));
    AVCodecContext codec = {.time_base = {1, 1000}};
    gsr_recorder *recorder = calloc(1, sizeof(*recorder));
    assert(recorder);
    gsr_replay_save *save = &recorder->replay_save;
    gsr_replay_save_init(save);
    const bool check_route = !strncmp(mode, "route", 5);
    const bool validate = !strcmp(mode, "validation") || check_route;
    if(validate) {
        recorder->dynamic_audio = true;
        recorder->callbacks.replay_saved = saved;
        recorder_prepare_replay_inventory(recorder);
    }
    const bool started = gsr_replay_save_start(save, &codec, 0, &(gsr_audio_capture){0}, &encoder,
        &(gsr_recorder_settings){0}, "mkv", false, NULL, GSR_SAVE_REPLAY_SECONDS_FULL);
    assert(started == (validate || !strcmp(mode, "replacement") || !strcmp(mode, "success")));
    if(!strcmp(mode, "early"))
        assert(!strcmp(save->error, "Could not open replay output: Permission denied"));
    if(validate) {
        recorder_report_replay_result(recorder, save->success, save->output_filepath);
        assert(saved_calls == 1);
        if(check_route) {
            assert(route_checks == 1);
            assert(!visible_at_route_check);
        }
    }
    assert(save->success == (!strcmp(mode, "success") || !strcmp(mode, "route-clean") || !strcmp(mode, "route")));
    free(recorder);
    gsr_replay_buffer_destroy(encoder.replay_buffer);
    pthread_mutex_destroy(&encoder.replay_mutex);
}
''', 'src/log.c', 'src/utils.c', 'src/replay_buffer/replay_buffer.c',
                'src/replay_buffer/replay_buffer_ram.c')
            for mode, content in modes:
                with self.subTest(mode=mode):
                    output = Path(directory) / mode
                    output.mkdir()
                    sample = output / "sample.mkv"
                    check_route = mode.startswith("route")
                    if check_route:
                        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
                                        "color=size=32x32:rate=1:duration=1", "-c:v", "mpeg4",
                                        "-threads", "1", sample], cwd=output, timeout=10, check=True)
                    result = subprocess.run([executable, output, mode, sample], cwd=output,
                                            capture_output=True, text=True, timeout=5)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    if mode == "validation" or check_route:
                        prefix = "shadowless-audio-replay-finalized: "
                        rows = [json.loads(line.split(prefix, 1)[1]) for line in result.stderr.splitlines()
                                if prefix in line]
                        success = mode in ("route-clean", "route")
                        self.assertEqual([row["success"] for row in rows], [success])
                        self.assertEqual(rows[0]["path"], str(output / "Replay.mkv") if success else None)
                        if mode == "route":
                            self.assertEqual(rows[0]["omitted"], [{"title": "Browser", "reason": "route-unavailable"}])
                            self.assertIsNone(rows[0]["reason"])
                        elif mode == "route-fatal":
                            self.assertEqual(rows[0]["reason"], "Replay audio is incomplete: PipeWire routes (router-disconnected)")
                        elif mode == "route-history":
                            self.assertEqual(rows[0]["reason"], "Replay audio is incomplete: PipeWire route history (route-unavailable)")
                    expected_files = ["Replay.mkv"] if content or mode in ("route-clean", "route") else []
                    self.assertEqual(sorted(path.name for path in output.iterdir()), expected_files)
                    if content:
                        self.assertEqual((output / "Replay.mkv").read_text(), content)

    def test_router_disconnect_is_sticky_and_reports_once(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#define GSR_APP_AUDIO
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#include <assert.h>
static void failure(const char *name, const char *reason, void *data) {
    assert(!strcmp(name, "PipeWire routes") && !strcmp(reason, "router-disconnected"));
    ++*(int*)data;
}
int main(void) {
    gsr_pipewire_audio router = {.dynamic_audio = true};
    assert(gsr_pipewire_audio_router_alive(&router));
    on_core_error_cb(&router, PW_ID_CORE, 0, -EPIPE, "injected");
    on_core_error_cb(&router, PW_ID_CORE, 0, -EPIPE, "injected again");
    assert(!gsr_pipewire_audio_router_alive(&router));
    int failures = 0;
    assert(gsr_pipewire_audio_describe_route_failures(&router, 0, failure, &failures) == 0);
    assert(failures == 1);
}
void pw_thread_loop_lock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_unlock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_signal(struct pw_thread_loop *loop, bool wait) { assert(!loop && !wait); }
''', 'src/log.c', 'src/utils.c')
            result = subprocess.run([executable], cwd=directory, capture_output=True, text=True,
                                    timeout=5, check=True)
            self.assertEqual(result.stderr.count("shadowless-audio-router-failed:"), 1)

    def test_replay_route_failures_expire_after_the_saved_window_moves_past_them(self):
        self.check_replay_route_windows("expiry")

    def test_short_route_outage_has_same_verdict_after_recovery(self):
        self.check_replay_route_windows("short")

    def test_disjoint_evicted_route_outages_preserve_healthy_window(self):
        self.check_replay_route_windows("gap")

    def check_replay_route_windows(self, mode):
        with tempfile.TemporaryDirectory() as directory:
            pruning = "#define TEST_PRUNING\n" if mode == "expiry" else ""
            executable = self.compile(directory, pruning + r'''
#define GSR_APP_AUDIO
#define clock_get_monotonic_seconds fixture_clock
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#undef clock_get_monotonic_seconds
#include <assert.h>
static double now;
double fixture_clock(void) { return now; }
void pw_thread_loop_lock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_unlock(struct pw_thread_loop *loop) { assert(!loop); }
static void failure(const char *name, const char *reason, void *data) {
    ++*(int*)data;
}
int main(int argc, char **argv) {
    gsr_pipewire_audio router = {.dynamic_audio = true};
    gsr_pipewire_audio_node app = {.name = "Browser", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_OUTPUT};
    int failures = 0;
    now = 10;
    dynamic_route_status(&router, &app, false);
    if(!strcmp(argv[1], "short")) {
        gsr_pipewire_audio_requested_link route = {.active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_REMAINDER,
            .input_name = "Remainder", .output_type = app.type};
        router.requested_links = &route;
        router.num_requested_links = 1;
        router.stream_nodes = &app;
        router.num_stream_nodes = 1;
        now = 10.25;
        assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 9, 10.125, failure, &failures) == 0);
        assert(failures == 1);
        dynamic_route_status(&router, &app, true);
        route.active = false;
        failures = 0;
        assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 9, 10.125, failure, &failures) == 0);
        assert(failures == 1);
        return 0;
    }
    now = 11;
    dynamic_route_status(&router, &app, false);
    now = 20;
    dynamic_route_status(&router, &app, true);
    // Both edges use the saved packet window, including a keyframe before the log entry.
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 8, 9, failure, &failures) == 0);
    assert(failures == 0);
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 9, 10.25, failure, &failures) == 0);
    assert(failures == 1);
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 18, 19, failure, &failures) == 0);
    assert(failures == 2);
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 21, 25, failure, &failures) == 0);
    assert(failures == 2);
    const bool gap = !strcmp(argv[1], "gap");
    if(gap) {
        now = 30;
        dynamic_route_status(&router, &app, false);
        now = 31;
        dynamic_route_status(&router, &app, true);
    }
    for(int i = 0; i < GSR_ROUTE_FAILURE_HISTORY; ++i) {
        now += 2;
        dynamic_route_status(&router, &app, false);
        now += 1;
        dynamic_route_status(&router, &app, true);
    }
    if(gap) {
        failures = 0;
        assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 22, 28, failure, &failures) == 0);
        assert(failures == 0);
        assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 18, 19, failure, &failures) == 0);
        assert(failures == 1);
        failures = 0;
        assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 30, 31, failure, &failures) == 0);
        assert(failures == 1);
        return 0;
    }
#ifdef TEST_PRUNING
    gsr_pipewire_audio_prune_replay_route_failures(&router, 20);
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 18, 19, failure, &failures) == 0);
    assert(failures == 3);
    gsr_pipewire_audio_prune_replay_route_failures(&router, 20.01);
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, 18, 19, failure, &failures) == 0);
    assert(failures == 3);
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, now + 1, now + 2, failure, &failures) == 0);
    assert(failures == 3);
    router.core_failed = true;
    assert(gsr_pipewire_audio_describe_replay_route_failures(&router, now + 1, now + 2, failure, &failures) == 0);
    assert(failures == 4);
#endif
}
''', 'src/log.c', 'src/utils.c')
            result = subprocess.run([executable, mode], cwd=directory, capture_output=True, text=True, timeout=5)
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_microphone_subscription_ack_and_stale_default_retry(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = self.compile(directory, r'''
#include <pulse/pulseaudio.h>
static pa_operation *request_default(pa_context *, pa_server_info_cb_t, void *);
static int broken_mainloop(pa_mainloop *, int, int *);
static void close_mainloop(pa_mainloop *);
#define pa_context_get_server_info request_default
#define pa_mainloop_iterate broken_mainloop
#define pa_mainloop_free close_mainloop
#include "ENGINE_SOURCE/src/recorder/audio_input.c"
#undef pa_context_get_server_info
#undef pa_mainloop_iterate
#undef pa_mainloop_free
#include <assert.h>
static int requests, iterations, frees;
static int broken_mainloop(pa_mainloop *loop, int block, int *retval) { ++iterations; return -1; }
static void close_mainloop(pa_mainloop *loop) { ++frees; }
static pa_operation *request_default(pa_context *context, pa_server_info_cb_t callback, void *userdata) {
    ++requests;
    return NULL; /* Inject an operation allocation failure. */
}
int main(void) {
    gsr_microphone_capture mic = {.follow_default = true, .default_known = true,
        .default_source = "old", .next_default_check = 2};
    microphone_subscription_ack(NULL, 0, &mic);
    assert(!mic.subscribed);
    microphone_subscription_ack(NULL, 1, &mic);
    assert(mic.subscribed);
    microphone_update_default(&mic, 1.9);
    assert(requests == 0);
    microphone_update_default(&mic, 2.0);
    assert(requests == 1 && mic.next_default_check == 2.5);
    assert(!strcmp(mic.default_source, "old"));
    microphone_update_default(&mic, 2.25);
    assert(requests == 1);
    microphone_update_default(&mic, 2.5);
    assert(requests == 2);
    microphone_default_cb(NULL, NULL, &mic);
    assert(!mic.default_lookup_ok && !strcmp(mic.default_source, "old"));
    const pa_server_info info = {.default_source_name = "new"};
    microphone_default_cb(NULL, &info, &mic);
    assert(mic.default_lookup_ok && !strcmp(mic.default_source, "new"));
    mic.chunk_offset = 4;
    gsr_microphone_capture_discard(&mic);
    assert(mic.chunk_offset == 0);
    int fake_loop;
    mic.loop = (pa_mainloop*)&fake_loop;
    const void *chunk = NULL;
    double latency = 0;
    bool connected = true;
    assert(!gsr_microphone_capture_read(&mic, &chunk, &latency, &connected));
    assert(!connected && !mic.loop && mic.status == MIC_LOST && iterations == 1 && frees == 1);
    assert(!gsr_microphone_capture_read(&mic, &chunk, &latency, &connected));
    assert(iterations == 1 && frees == 1);
}
''', 'src/log.c', 'src/utils.c')
            result = subprocess.run([executable], cwd=directory, capture_output=True, text=True,
                                    timeout=5, check=True)
            self.assertEqual(result.stderr.count('"state":"lost"'), 1)
