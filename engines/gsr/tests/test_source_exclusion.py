"""Source-level PipeWire application exclusion (patch 0420) without an audio server."""
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class SourceExclusionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.directory = directory.name
        cls.executable = compile_fixture(
            cls.directory, SOURCE.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
            ["libavformat", "libavcodec", "libavutil", "libavfilter",
             "libpipewire-0.3", "libdrm", "x11", "xrandr"],
            ["src/log.c", "src/json.c", "src/utils.c"],
        )

    def run_case(self, mode):
        result = subprocess.run([self.executable, mode], cwd=self.directory,
                                capture_output=True, text=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stderr

    def test_pre_excluded_app_is_never_linked_or_discovered(self):
        self.assertNotIn("shadowless-audio-app-failed", self.run_case("pre-excluded"))

    def test_late_multistream_and_restart_stay_unlinked(self):
        self.assertNotIn('"Secret"', self.run_case("late-and-restart"))

    def test_live_exclusion_tears_down_stem_links_without_outage_and_reinclude_restores(self):
        self.assertNotIn('"Secret"', self.run_case("live-toggle"))

    def test_rename_to_excluded_app_detaches_without_outage(self):
        self.assertNotIn("shadowless-audio-app-failed", self.run_case("rename-excluded"))

    def test_discovery_skips_excluded_apps_until_reincluded(self):
        with tempfile.TemporaryDirectory() as directory:
            exe = compile_fixture(
                directory, DISCOVERY_SOURCE.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
                ["libavformat", "libavcodec", "libavutil", "libavfilter",
                 "libpipewire-0.3", "libdrm", "x11", "xrandr"],
                ["src/log.c", "src/json.c", "src/utils.c"],
            )
            result = subprocess.run([exe], cwd=directory, capture_output=True, text=True, timeout=5)
            self.assertEqual(result.returncode, 0, result.stderr)


SOURCE = r'''
#define GSR_APP_AUDIO
#include <pipewire/pipewire.h>
#include <assert.h>
#include <string.h>

static int establish_calls;
static struct pw_proxy *fixture_create_link(struct pw_core *core, const char *factory,
        const char *type, uint32_t version, const struct spa_dict *props, size_t user_data_size) {
    (void)core; (void)factory; (void)type; (void)version; (void)props; (void)user_data_size;
    ++establish_calls;
    return NULL;
}
#undef pw_core_create_object
#define pw_core_create_object fixture_create_link
#define clock_get_monotonic_seconds fixture_clock
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#undef clock_get_monotonic_seconds
#undef pw_core_create_object

static double now = 10.0;
double fixture_clock(void) { return now; }
void pw_thread_loop_lock(struct pw_thread_loop *loop) { (void)loop; }
void pw_thread_loop_unlock(struct pw_thread_loop *loop) { (void)loop; }
void pw_thread_loop_signal(struct pw_thread_loop *loop, bool wait) { (void)loop; (void)wait; }

static bool fixture_excluded(char *choices, const char *name) {
    return choices && name && strcasestr(choices, name) != NULL;
}

static void fail_on_omission(const char *name, const char *reason, void *data) {
    (void)reason;
    if(!strcasecmp(name, "Secret"))
        ++*(int *)data;
}

static size_t links_for_node(const gsr_pipewire_audio *router, uint32_t node_id) {
    size_t count = 0;
    for(size_t i = 0; i < router->num_owned_links; ++i) {
        if(router->owned_links[i].output_node_id == node_id)
            ++count;
    }
    return count;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    const char *mode = argv[1];

    gsr_pipewire_audio router = {.dynamic_audio = true, .running = true};
    gsr_pipewire_audio_node nodes[8] = {
        {.id = 10, .name = "Secret", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_OUTPUT, .is_application = true},
        {.id = 11, .name = "Discord", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_OUTPUT, .is_application = true},
        {.id = 20, .name = "StemSecret", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT},
        {.id = 21, .name = "StemDiscord", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT},
        {.id = 22, .name = "Remainder", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT},
    };
    gsr_pipewire_audio_port ports[16] = {
        {.id = 101, .node_id = 10, .name = "output_FL"}, {.id = 102, .node_id = 10, .name = "output_FR"},
        {.id = 111, .node_id = 11, .name = "output_FL"}, {.id = 112, .node_id = 11, .name = "output_FR"},
        {.id = 201, .node_id = 20, .name = "input_FL"},  {.id = 202, .node_id = 20, .name = "input_FR"},
        {.id = 211, .node_id = 21, .name = "input_FL"},  {.id = 212, .node_id = 21, .name = "input_FR"},
        {.id = 221, .node_id = 22, .name = "input_FL"},  {.id = 222, .node_id = 22, .name = "input_FR"},
    };
    gsr_pipewire_audio_requested_output out_secret = {.name = "Secret"};
    gsr_pipewire_audio_requested_output out_discord = {.name = "Discord"};
    gsr_pipewire_audio_requested_link requests[3] = {
        {.outputs = &out_secret, .num_outputs = 1, .input_name = "StemSecret",
         .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_STEM},
        {.outputs = &out_discord, .num_outputs = 1, .input_name = "StemDiscord",
         .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_STEM},
        {.input_name = "Remainder", .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_REMAINDER},
    };
    router.stream_nodes = nodes;
    router.num_stream_nodes = 5;
    router.ports = ports;
    router.num_ports = 10;
    router.requested_links = requests;
    router.num_requested_links = 3;
    router.num_active_stems = 2;

    if(!strcmp(mode, "pre-excluded")) {
        char choices[] = "Secret";
        gsr_pipewire_audio_set_app_choices(&router, choices, fixture_excluded);
        assert(!gsr_pipewire_audio_should_link(&router, &requests[0], &nodes[0]));
        assert(!gsr_pipewire_audio_should_link(&router, &requests[2], &nodes[0]));
        assert(gsr_pipewire_audio_should_link(&router, &requests[1], &nodes[1]));
        /* Even past stem cap, excluded app must never enter PC (other) remainder. */
        router.num_active_stems = GSR_MAX_DYNAMIC_AUDIO_APPS;
        assert(!gsr_pipewire_audio_should_link(&router, &requests[2], &nodes[0]));
        assert(links_for_node(&router, 10) == 0);
        int omissions = 0;
        assert(!gsr_pipewire_audio_describe_replay_route_failures(&router, 9, 12, fail_on_omission, &omissions));
        assert(omissions == 0);
        return 0;
    }

    if(!strcmp(mode, "late-and-restart")) {
        char choices[] = "Secret";
        gsr_pipewire_audio_set_app_choices(&router, choices, fixture_excluded);
        /* Second browser stream + restarted node with same excluded app name. */
        nodes[5] = (gsr_pipewire_audio_node){
            .id = 12, .name = "Secret", .type = GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_OUTPUT, .is_application = true,
        };
        ports[10] = (gsr_pipewire_audio_port){.id = 121, .node_id = 12, .name = "output_FL"};
        ports[11] = (gsr_pipewire_audio_port){.id = 122, .node_id = 12, .name = "output_FR"};
        router.num_stream_nodes = 6;
        router.num_ports = 12;
        reconcile_dynamic_links(&router);
        assert(!gsr_pipewire_audio_should_link(&router, &requests[0], &nodes[5]));
        assert(!gsr_pipewire_audio_should_link(&router, &requests[2], &nodes[5]));
        assert(links_for_node(&router, 10) == 0 && links_for_node(&router, 12) == 0);
        int omissions = 0;
        now = 12.0;
        assert(!gsr_pipewire_audio_describe_replay_route_failures(&router, 9, now, fail_on_omission, &omissions));
        assert(omissions == 0);
        return 0;
    }

    if(!strcmp(mode, "live-toggle")) {
        /* Start with Secret routed and healthy on its dedicated stem. */
        gsr_pipewire_audio_link_state *s0 = calloc(1, sizeof(*s0));
        gsr_pipewire_audio_link_state *s1 = calloc(1, sizeof(*s1));
        assert(s0 && s1);
        *s0 = (gsr_pipewire_audio_link_state){.router = &router, .output_node_id = 10, .input_node_id = 20, .bound = true, .established = true};
        *s1 = (gsr_pipewire_audio_link_state){.router = &router, .output_node_id = 10, .input_node_id = 20, .bound = true, .established = true};
        router.owned_links = calloc(2, sizeof(*router.owned_links));
        assert(router.owned_links);
        router.owned_links[0] = (gsr_pipewire_audio_owned_link){.output_port_id = 101, .input_port_id = 201, .output_node_id = 10, .input_node_id = 20, .state = s0};
        router.owned_links[1] = (gsr_pipewire_audio_owned_link){.output_port_id = 102, .input_port_id = 202, .output_node_id = 10, .input_node_id = 20, .state = s1};
        router.num_owned_links = 2;
        nodes[0].ever_routed = true;

        /* Live exclusion immediately tears down owned stem links with zero route outage. */
        char choices[] = "Secret";
        gsr_pipewire_audio_set_app_choices(&router, choices, fixture_excluded);
        assert(links_for_node(&router, 10) == 0);
        assert(!nodes[0].ever_routed && nodes[0].missing_route_since == 0.0);
        int omissions = 0;
        now = 12.0;
        assert(!gsr_pipewire_audio_describe_replay_route_failures(&router, 9, now, fail_on_omission, &omissions));
        assert(omissions == 0);

        /* Re-including restores eligibility. */
        char empty[] = "";
        gsr_pipewire_audio_set_app_choices(&router, empty, fixture_excluded);
        assert(gsr_pipewire_audio_should_link(&router, &requests[0], &nodes[0]));
        free(router.owned_links);
        return 0;
    }

    if(!strcmp(mode, "rename-excluded")) {
        char choices[] = "Secret";
        router.app_choices = choices;
        router.app_excluded = fixture_excluded;
        /* Heap-allocated name so on_node_info_cb can free/replace it. */
        nodes[1].name = strdup("Discord");
        nodes[1].ever_routed = true;
        gsr_pipewire_audio_link_state *s0 = calloc(1, sizeof(*s0));
        assert(s0);
        *s0 = (gsr_pipewire_audio_link_state){.router = &router, .output_node_id = 11, .input_node_id = 21, .bound = true, .established = true};
        router.owned_links = calloc(1, sizeof(*router.owned_links));
        assert(router.owned_links);
        router.owned_links[0] = (gsr_pipewire_audio_owned_link){.output_port_id = 111, .input_port_id = 211, .output_node_id = 11, .input_node_id = 21, .state = s0};
        router.num_owned_links = 1;

        gsr_pipewire_audio_node_binding binding = {.self = &router, .node_id = 11};
        const struct spa_dict_item items[] = {
            {PW_KEY_APP_NAME, "Secret"},
            {PW_KEY_MEDIA_CLASS, "Stream/Output/Audio"},
        };
        struct spa_dict props = SPA_DICT_INIT_ARRAY(items);
        on_node_info_cb(&binding, &(struct pw_node_info){.change_mask = PW_NODE_CHANGE_MASK_PROPS, .props = &props});
        assert(links_for_node(&router, 11) == 0);
        assert(nodes[1].missing_route_since == 0.0);
        int omissions = 0;
        now = 12.0;
        assert(!gsr_pipewire_audio_describe_replay_route_failures(&router, 9, now, fail_on_omission, &omissions));
        assert(omissions == 0);
        free(nodes[1].name);
        free(router.owned_links);
        return 0;
    }

    return 1;
}
'''

DISCOVERY_SOURCE = r'''
#define GSR_APP_AUDIO
#include "ENGINE_SOURCE/src/recorder/recorder.c"
#include <assert.h>

static bool has_secret = true;
void gsr_pipewire_audio_for_each_app(gsr_pipewire_audio *self,
        bool (*callback)(const char *name, void *userdata), void *userdata) {
    (void)self;
    if(has_secret && !callback("Secret", userdata))
        return;
    callback("Discord", userdata);
}

int main(void) {
    gsr_recorder *r = calloc(1, sizeof(*r));
    assert(r);
    r->app_choices = strdup("{\"secret\":{\"game\":false,\"included\":false}}");
    assert(r->app_choices);
    char candidate[GSR_AUDIO_INPUT_NAME_MAX_SIZE] = {0};
    assert(recorder_find_app(r, candidate));
    assert(!strcmp(candidate, "Discord"));
    /* Re-including Secret allows discovery to select it. */
    free(r->app_choices);
    r->app_choices = strdup("{\"secret\":{\"game\":false,\"included\":true}}");
    candidate[0] = '\0';
    assert(recorder_find_app(r, candidate));
    assert(!strcmp(candidate, "Secret"));
    free(r->app_choices);
    free(r);
}
'''
