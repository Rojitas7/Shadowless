"""PipeWire node updates and teardown ordering without an audio server."""
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class RouteDepartureTests(unittest.TestCase):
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

    def run_case(self, mode):
        result = subprocess.run([self.executable, mode], cwd=self.directory,
                                capture_output=True, text=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_state_updates_keep_the_playback_identity(self):
        self.run_case("identity")

    def test_teardown_before_the_server_reply_leaves_no_outage(self):
        self.run_case("departure")

    def test_save_during_teardown_waits_for_the_node_removal(self):
        self.run_case("save")

    def test_loss_on_a_surviving_node_remains_in_history_after_departure(self):
        self.run_case("loss")

    def test_link_recovery_before_the_server_reply_confirms_the_outage(self):
        self.run_case("recovery")

    def test_setup_timeout_remains_in_history_after_departure(self):
        self.run_case("timeout")


SOURCE = r'''
#include <pipewire/pipewire.h>
#include <assert.h>

static int fixture_sync(struct pw_core *core, uint32_t id, int previous);
#undef pw_core_sync
#define pw_core_sync fixture_sync
#define clock_get_monotonic_seconds fixture_clock
#define GSR_APP_AUDIO
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#undef clock_get_monotonic_seconds

static double now;
static int sync_sequence;
static gsr_pipewire_audio *waiting_router;
double fixture_clock(void) { return now; }
void pw_thread_loop_lock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_unlock(struct pw_thread_loop *loop) { assert(!loop); }
void pw_thread_loop_signal(struct pw_thread_loop *loop, bool wait) { assert(!loop && !wait); }

static int fixture_sync(struct pw_core *core, uint32_t id, int previous) {
    assert(core && id == PW_ID_CORE);
    return ++sync_sequence;
}

int pw_thread_loop_get_time(struct pw_thread_loop *loop, struct timespec *deadline, int64_t timeout) {
    assert(!loop && timeout > 0);
    *deadline = (struct timespec){0};
    return 0;
}

int pw_thread_loop_timed_wait_full(struct pw_thread_loop *loop, const struct timespec *deadline) {
    assert(!loop && waiting_router && sync_sequence >= 2);
    registry_event_global_remove(waiting_router, 1);
    on_core_done_cb(waiting_router, PW_ID_CORE, 1);
    on_core_done_cb(waiting_router, PW_ID_CORE, sync_sequence);
    return 0;
}

static bool check_name(const char *name, void *userdata) {
    assert(!strcmp(name, userdata));
    return true;
}

static void omit(const char *name, const char *reason, void *userdata) {
    assert(!strcmp(name, "Music") && !strcmp(reason, "route-unavailable"));
    ++*(int *)userdata;
}

static int omissions(gsr_pipewire_audio *router) {
    int count = 0;
    assert(!gsr_pipewire_audio_describe_replay_route_failures(router, 9, now, omit, &count));
    return count;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    const char *mode = argv[1];
    gsr_pipewire_audio router = {.dynamic_audio = true, .running = true, .core = (struct pw_core *)1};
    gsr_pipewire_audio_node_binding binding = {.self = &router, .node_id = 1};
    const struct spa_dict_item props_items[] = {
        {PW_KEY_APP_NAME, "Music"},
        {PW_KEY_NODE_NAME, "Music stream"},
        {PW_KEY_MEDIA_CLASS, "Stream/Output/Audio"},
    };
    struct spa_dict props = SPA_DICT_INIT_ARRAY(props_items);
    on_node_info_cb(&binding, &(struct pw_node_info){.change_mask = PW_NODE_CHANGE_MASK_ALL, .props = &props});
    assert(router.num_stream_nodes == 1);

    if(!strcmp(mode, "identity")) {
        struct spa_dict empty = {0};
        on_node_info_cb(&binding, &(struct pw_node_info){
            .change_mask = PW_NODE_CHANGE_MASK_STATE, .state = PW_NODE_STATE_RUNNING, .props = &empty,
        });
        assert(router.stream_nodes[0].is_application);
        gsr_pipewire_audio_for_each_app(&router, check_name, "Music");
        assert(!strcmp(router.stream_nodes[0].name, "Music"));
        registry_event_global_remove(&router, 1);
        free(router.stream_nodes);
        return 0;
    }

    gsr_pipewire_audio_add_node(&router, 2, "Stem", GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT, false, false);
    gsr_pipewire_audio_requested_output output = {.name = "Music"};
    gsr_pipewire_audio_requested_link route = {
        .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_STEM, .input_name = "Stem",
        .outputs = &output, .num_outputs = 1,
    };
    router.requested_links = &route;
    router.num_requested_links = 1;
    now = 10;
    if(!strcmp(mode, "timeout")) {
        gsr_pipewire_audio_create_link(&router, &route);
        now += 0.5;
        registry_event_global_remove(&router, 1);
        assert(omissions(&router) == 1);
        assert(gsr_pipewire_audio_route_failures(&router, false) == 1);
    } else {
        gsr_pipewire_audio_link_state state = {.router = &router, .output_node_id = 1, .input_node_id = 2};
        gsr_pipewire_audio_owned_link link = {
            .output_node_id = 1, .input_node_id = 2, .output_port_id = 11, .state = &state,
        };
        router.owned_links = &link;
        router.num_owned_links = 1;
        owned_link_bound(&state, 30);
        owned_link_info(&state, &(struct pw_link_info){.state = PW_LINK_STATE_ACTIVE});
        update_dynamic_route(&router, &router.stream_nodes[0], true);
        now = 11;
        owned_link_info(&state, &(struct pw_link_info){.state = PW_LINK_STATE_INIT});
        const bool recovered = !strcmp(mode, "recovery");
        if(recovered) {
            now += 0.125;
            owned_link_info(&state, &(struct pw_link_info){.state = PW_LINK_STATE_ACTIVE});
        }
        owned_link_removed(&state);
        registry_event_global_remove(&router, 11);
        now += 0.125;
        if(!strcmp(mode, "loss")) {
            on_core_done_cb(&router, PW_ID_CORE, sync_sequence);
            assert(omissions(&router) == 1);
            registry_event_global_remove(&router, 1);
            assert(omissions(&router) == 1);
        } else if(!strcmp(mode, "save")) {
            waiting_router = &router;
            assert(omissions(&router) == 0);
            assert(router.num_stream_nodes == 1);
        } else {
            registry_event_global_remove(&router, 1);
            on_core_done_cb(&router, PW_ID_CORE, sync_sequence);
            assert(omissions(&router) == (recovered ? 1 : 0));
        }
    }
    gsr_pipewire_audio_prune_replay_route_failures(&router, DBL_MAX);
    registry_event_global_remove(&router, 2);
    free(router.stream_nodes);
}
'''
