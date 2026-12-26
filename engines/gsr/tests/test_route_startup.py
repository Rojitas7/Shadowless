"""First-link setup and subsequent outages using a synthetic PipeWire graph."""
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class RouteStartupTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.directory = directory.name
        cls.executable = compile_fixture(
            cls.directory, SOURCE.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
            ["libpipewire-0.3", "libdrm", "x11", "xrandr"],
            ["src/log.c", "src/json.c", "src/utils.c"],
        )

    def run_case(self, case):
        result = subprocess.run([self.executable, case], cwd=self.directory,
                                capture_output=True, text=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stderr

    def test_save_while_first_link_is_pending(self):
        self.assertNotIn("shadowless-audio-app-failed", self.run_case("pending"))

    def test_port_late_setup_leaves_no_outage_history(self):
        self.assertNotIn("shadowless-audio-app-failed", self.run_case("setup"))

    def test_loss_after_setup_is_reported_even_after_recovery(self):
        self.assertNotIn("shadowless-audio-app-failed", self.run_case("loss"))

    def test_first_link_timeout_is_reported_even_after_recovery(self):
        self.assertEqual(self.run_case("timeout").count("shadowless-audio-app-failed:"), 1)


SOURCE = r'''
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
    assert(!strcmp(name, "Browser"));
    assert(!strcmp(reason, "route-unavailable"));
    ++*(int *)data;
}

static int replay_omissions(gsr_pipewire_audio *router, double start, double end) {
    int omissions = 0;
    assert(!gsr_pipewire_audio_describe_replay_route_failures(router, start, end, omit, &omissions));
    return omissions;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    const char *mode = argv[1];
    gsr_pipewire_audio_node nodes[] = {
        {.id = 1, .name = "Browser", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_OUTPUT, .is_application = true},
        {.id = 2, .name = "Stem", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT},
    };
    gsr_pipewire_audio_port ports[] = {
        {.id = 21, .node_id = 2, .name = "input_FL"},
        {.id = 22, .node_id = 2, .name = "input_FR"},
        {.id = 11, .node_id = 1, .name = "output_FL"},
        {.id = 12, .node_id = 1, .name = "output_FR"},
    };
    gsr_pipewire_audio_requested_output output = {.name = "Browser"};
    gsr_pipewire_audio_requested_link request = {
        .outputs = &output, .num_outputs = 1, .input_name = "Stem",
        .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_STEM,
    };
    gsr_pipewire_audio router = {
        .dynamic_audio = true, .stream_nodes = nodes, .num_stream_nodes = 2,
        .ports = ports, .num_ports = 2, .requested_links = &request, .num_requested_links = 1,
    };
    gsr_pipewire_audio_link_state states[] = {
        {.router = &router, .output_node_id = 1, .input_node_id = 2},
        {.router = &router, .output_node_id = 1, .input_node_id = 2},
    };
    gsr_pipewire_audio_owned_link links[] = {
        {.output_port_id = 11, .input_port_id = 21, .state = &states[0], .attempted_at = 10.25},
        {.output_port_id = 12, .input_port_id = 22, .state = &states[1], .attempted_at = 10.25},
    };

    now = 10;
    gsr_pipewire_audio_create_link(&router, &request); /* Output ports have yet to arrive. */
    if(!strcmp(mode, "pending")) {
        now = 10.25;
        assert(replay_omissions(&router, 9, now) == 0);
        assert(gsr_pipewire_audio_route_failures(&router, true) == 0);
        int omissions = 0;
        assert(!gsr_pipewire_audio_describe_route_failures(&router, 0, omit, &omissions));
        assert(omissions == 0);
        return 0;
    }

    const bool timed_out = !strcmp(mode, "timeout");
    if(timed_out) {
        now = 10.5;
        assert(replay_omissions(&router, 9, now) == 1);
        assert(gsr_pipewire_audio_route_failures(&router, false) == 1);
    }

    now += 0.25;
    router.num_ports = 4;
    router.owned_links = links;
    router.num_owned_links = 2;
    for(size_t i = 0; i < 2; ++i) {
        owned_link_bound(&states[i], 30 + i);
        owned_link_info(&states[i], &(struct pw_link_info){.state = PW_LINK_STATE_ACTIVE});
    }
    gsr_pipewire_audio_create_link(&router, &request);
    if(!strcmp(mode, "loss")) {
        now = 11;
        owned_link_info(&states[0], &(struct pw_link_info){.state = PW_LINK_STATE_NEGOTIATING});
        assert(replay_omissions(&router, 10.5, now) == 1);
        now = 11.125;
        owned_link_info(&states[0], &(struct pw_link_info){.state = PW_LINK_STATE_ACTIVE});
        assert(replay_omissions(&router, 10.5, now) == 1);
        assert(replay_omissions(&router, 11.25, 12) == 0);
    } else {
        assert(replay_omissions(&router, 9, now) == (timed_out ? 1 : 0));
        assert(gsr_pipewire_audio_route_failures(&router, true) == (timed_out ? 1 : 0));
    }
    gsr_pipewire_audio_prune_replay_route_failures(&router, DBL_MAX);
}
'''
