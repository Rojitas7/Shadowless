"""G3 regressions using synthetic discovery, spool and PipeWire events."""
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class AudioFix4Tests(unittest.TestCase):
    def run_fixture(self, source, extra=()):
        with tempfile.TemporaryDirectory() as directory:
            executable = compile_fixture(
                directory, source.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
                ["libavformat", "libavcodec", "libavutil", "libavfilter",
                 "libdrm", "libpipewire-0.3", "x11", "xrandr"],
                ["src/log.c", *extra],
            )
            result = subprocess.run([executable], cwd=directory, capture_output=True,
                                    text=True, timeout=5)
            self.assertEqual(result.returncode, 0, result.stderr)

    def recorder_source(self):
        source = (ENGINE / "src/recorder/recorder.c").read_text()
        return '#pragma GCC diagnostic ignored "-Wunused-function"\n#define GSR_APP_AUDIO\n' + source.replace('#include "../../include/', '#include "ENGINE_SOURCE/include/')

    def test_start_during_drain_survives_until_the_previous_recording_finalizes(self):
        source = self.recorder_source()
        stop = source.index("static bool recorder_stop_replay_recording_output(")
        toggle = source.index("static void recorder_apply_replay_recording_toggle(", stop)
        gate_end = source.index("    if(request == GSR_REPLAY_RECORDING_REQUEST_NONE)", toggle)
        next_function = source.index("\n#ifdef GSR_APP_AUDIO\nstatic void recorder_collect_replay_route_omissions", gate_end)
        source = source[:stop] + r'''
static double now;
double clock_get_monotonic_seconds(void) { return now; }
static gsr_audio_finalizer finalizer;
static bool recorder_stop_replay_recording_output(gsr_recorder *self) {
    self->replay_recording_drain_deadline = 0;
    self->replay_recording = false;
    self->audio_finalizer = &finalizer;
    return true;
}
static int consumed;
''' + source[toggle:gate_end] + r'''
    consumed = request;
}
''' + source[next_function:]
        self.run_fixture(source + r'''
int main(void) {
    gsr_recorder *self = calloc(1, sizeof(*self));
    self->replay_recording = true;
    self->replay_recording_drain_deadline = 1.15;
    now = 1.10;
    gsr_recorder_start_replay_recording(self);
    recorder_apply_replay_recording_toggle(self);
    assert(consumed == GSR_REPLAY_RECORDING_REQUEST_NONE);
    now = 1.16;
    recorder_apply_replay_recording_toggle(self);
    recorder_apply_replay_recording_toggle(self);
    assert(!self->replay_recording && consumed == GSR_REPLAY_RECORDING_REQUEST_NONE);
    self->audio_finalizer = NULL;
    recorder_apply_replay_recording_toggle(self);
    assert(consumed == GSR_REPLAY_RECORDING_REQUEST_START);
    recorder_apply_replay_recording_toggle(self);
    assert(consumed == GSR_REPLAY_RECORDING_REQUEST_NONE);
    free(self);
}
''')

    def test_late_spool_failure_keeps_the_stem_for_the_next_recording(self):
        source = self.recorder_source()
        start = source.index("static bool recorder_start_audio_spool(")
        end = source.index("\n#ifdef GSR_APP_AUDIO", start)
        source = source[:start] + r'''
static int spool_attempts;
static bool recorder_start_audio_spool(gsr_recorder *self, gsr_audio_track *track) {
    assert(self->spooling && track->dynamic_source);
    return ++spool_attempts > 1;
}
''' + source[end:]
        self.run_fixture(source + r'''
int gsr_audio_capture_start_track(gsr_audio_capture *self, gsr_audio_track *track) {
    return GSR_ERROR_OK;
}
int main(void) {
    gsr_recorder *self = calloc(1, sizeof(*self));
    self->spooling = true;
    gsr_audio_track track = {.dynamic_source = true};
    strcpy(track.name, "App: Browser");
    assert(!recorder_start_optional_track(self, &track));
    assert(gsr_audio_inventory_has_omissions(&self->recording_inventory));
    self->spooling = false;
    self->dynamic_audio = self->audio_started = self->settings.is_replaying = true;
    gsr_audio_track *tracks[] = {&track};
    self->audio_capture.tracks = tracks;
    self->audio_capture.num_tracks = 1;
    char spool_root[PATH_MAX];
    assert(getcwd(spool_root, sizeof(spool_root)));
    assert(setenv("SHADOWLESS_AUDIO_SPOOL_DIR", spool_root, 1) == 0);
    assert(recorder_begin_audio_spools(self));
    assert(spool_attempts == 2);
    assert(!gsr_audio_inventory_has_omissions(&self->recording_inventory));
    assert(!self->spool_failed);
    self->replay_recording_drain_deadline = 1.15;
    assert(!recorder_start_optional_track(self, &track));
    assert(spool_attempts == 2);
    free(self);
}
''', ["src/json.c"])

    def test_stop_abandons_a_stalled_private_discovery(self):
        source = self.recorder_source()
        start = source.index("static int recorder_setup_audio_track(")
        end = source.index("\nstatic bool recorder_start_audio_spool", start)
        source = source[:start] + r'''
static atomic_bool opened, release_open, cleaned;
static int recorder_setup_audio_track(gsr_recorder *self, const gsr_merged_audio_inputs *inputs,
        int index, gsr_audio_track *track) {
    atomic_store(&opened, true);
    while(!atomic_load(&release_open))
        av_usleep(1000);
    assert(self->dynamic_audio && !strcmp(self->settings.ffmpeg_audio_opts, "owned options"));
    return GSR_ERROR_OK;
}
''' + source[end:]
        start = source.index("static void recorder_register_app(")
        end = source.index("\ntypedef struct {", start)
        source = source[:start] + r'''
static void recorder_register_app(gsr_recorder *self, gsr_audio_track *track) { assert(0); }
''' + source[end:]
        self.run_fixture(source + r'''
void gsr_audio_track_deinit(gsr_audio_track *track) { atomic_store(&cleaned, true); }
void gsr_pipewire_audio_set_app_choices(gsr_pipewire_audio *self, char *choices,
        bool (*app_excluded)(char *, const char *)) { assert(0); }
void gsr_pipewire_audio_for_each_app(gsr_pipewire_audio *self,
        gsr_pipewire_audio_app_query_callback callback, void *userdata) {
    callback("Browser", userdata);
}
int main(void) {
    gsr_recorder *self = calloc(1, sizeof(*self));
    self->dynamic_audio = true;
    char *options = strdup("owned options");
    self->settings.ffmpeg_audio_opts = options;
    recorder_discover_audio(self);
    while(!atomic_load(&opened))
        av_usleep(1000);
    recorder_join_audio_discovery(self);
    assert(!self->audio_discovery && !atomic_load(&cleaned));
    free(options);
    free(self);
    atomic_store(&release_open, true);
    while(!atomic_load(&cleaned))
        av_usleep(1000);
}
''', ["src/json.c"])

    def test_link_state_loss_between_polls_reaches_the_saved_window(self):
        self.check_routes("check_short_link_transition();")

    def test_pinned_outage_history_is_bounded_and_eviction_fails_closed(self):
        self.check_routes("check_pinned_history();")

    def test_recording_inventory_uses_the_window_for_a_recovered_outage(self):
        self.run_fixture(r'''
#define GSR_APP_AUDIO
#define clock_get_monotonic_seconds fixture_clock
#include "ENGINE_SOURCE/src/recorder/recorder.c"
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#undef clock_get_monotonic_seconds

static double now;
double fixture_clock(void) { return now; }
void pw_thread_loop_lock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_unlock(struct pw_thread_loop *loop) { assert(!loop); }

int main(void) {
    gsr_recorder *self = calloc(1, sizeof(*self));
    gsr_pipewire_audio router = {.dynamic_audio = true};
    gsr_pipewire_audio_node app = {.name = "Browser"};
    now = 10.0;
    dynamic_route_status(&router, &app, false);
    now = 10.125;
    dynamic_route_status(&router, &app, true);
    self->spooling = true;
    self->pipewire_audio = &router;
#ifdef GSR_REPLAY_ROUTE_FAILURE_HISTORY
    self->recording_wall_start = 9.0;
    self->recording_wall_end = 10.1;
#endif
    recorder_check_recording_routes(self);
    assert(gsr_audio_inventory_has_omissions(&self->recording_inventory));
#ifdef GSR_REPLAY_ROUTE_FAILURE_HISTORY
    memset(&self->recording_inventory, 0, sizeof(self->recording_inventory));
    self->recording_wall_start = 10.2;
    self->recording_wall_end = 11.0;
    recorder_check_recording_routes(self);
    assert(!gsr_audio_inventory_has_omissions(&self->recording_inventory));
#endif
    prune_replay_route_failures(&router, DBL_MAX);
    free(self);
}
''', ["src/json.c", "src/utils.c"])

    def check_routes(self, call):
        self.run_fixture(r'''
#define GSR_APP_AUDIO
#define clock_get_monotonic_seconds fixture_clock
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#undef clock_get_monotonic_seconds
#include <assert.h>

static double now;
double fixture_clock(void) { return now; }
void pw_thread_loop_lock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_unlock(struct pw_thread_loop *loop) { assert(!loop); }
static void omit(const char *name, const char *reason, void *data) {
    assert(!strcmp(reason, "route-unavailable"));
    ++*(int *)data;
}
void check_short_link_transition(void) {
    gsr_pipewire_audio_node nodes[] = {
        {.id = 1, .name = "Browser", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_OUTPUT, .is_application = true},
        {.id = 2, .name = "Stem", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT},
    };
    gsr_pipewire_audio_requested_output output = {.name = "Browser"};
    gsr_pipewire_audio_requested_link request = {.outputs = &output, .num_outputs = 1,
        .input_name = "Stem", .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_STEM};
    gsr_pipewire_audio router = {.dynamic_audio = true, .stream_nodes = nodes, .num_stream_nodes = 2,
        .requested_links = &request, .num_requested_links = 1};
    gsr_pipewire_audio_link_state link = {.bound = true, .established = true};
#ifdef GSR_REPLAY_ROUTE_FAILURE_HISTORY
    link.router = &router;
    link.output_node_id = 1;
    link.input_node_id = 2;
#endif
    now = 10.0;
    struct pw_link_info info = {.state = PW_LINK_STATE_NEGOTIATING};
    owned_link_info(&link, &info);
    now = 10.05;
    info.state = PW_LINK_STATE_ACTIVE;
    owned_link_info(&link, &info);
    dynamic_route_status(&router, &nodes[0], true);
    request.active = false;
    int omissions = 0;
    gsr_pipewire_audio_describe_replay_route_failures(&router, 9.0, 10.025, omit, &omissions);
    assert(omissions == 1);
    gsr_pipewire_audio_describe_replay_route_failures(&router, 10.06, 11.0, omit, &omissions);
    assert(omissions == 1);
    prune_replay_route_failures(&router, DBL_MAX);
}
void check_pinned_history(void) {
    gsr_pipewire_audio router = {.dynamic_audio = true};
    gsr_pipewire_audio_node app = {.name = "Browser"};
    for(int i = 0; i < 8192; ++i) {
        now = i + 1;
        dynamic_route_status(&router, &app, false);
        now += 0.125;
        dynamic_route_status(&router, &app, true);
#ifdef GSR_REPLAY_ROUTE_FAILURE_HISTORY
        assert(router.num_replay_route_failures <= GSR_REPLAY_ROUTE_FAILURE_HISTORY);
#endif
    }
    int omissions = 0;
    const uint64_t unlisted = gsr_pipewire_audio_describe_replay_route_failures(&router, 1, now, omit, &omissions);
    assert(omissions > 0 && omissions + unlisted <= 1025);
    omissions = 0;
    const uint64_t evicted = gsr_pipewire_audio_describe_replay_route_failures(&router, 1, 1.1, omit, &omissions);
    assert(omissions + evicted > 0);
    omissions = 0;
    assert(!gsr_pipewire_audio_describe_replay_route_failures(&router, now + 1, now + 2, omit, &omissions));
    assert(omissions == 0);
    prune_replay_route_failures(&router, DBL_MAX);
}
int main(void) {
''' + call + r'''
}
''', ["src/json.c", "src/utils.c"])
