#include <pipewire/pipewire.h>
#include <assert.h>
#include <pthread.h>

static int fake_sync(struct pw_core *core, uint32_t id, int previous);
#undef pw_core_sync
#define pw_core_sync fake_sync
#define clock_get_monotonic_seconds fixture_clock
#define GSR_APP_AUDIO
#define GSR_MAX_DYNAMIC_AUDIO_APPS 1
#include "ENGINE_SOURCE/src/recorder/recorder.c"
#include "ENGINE_SOURCE/src/recorder/recording_clock.c"
#include "ENGINE_SOURCE/src/pipewire_audio.c"
#undef clock_get_monotonic_seconds

static double now = 10;
static struct pw_thread_loop *const fake_loop = (struct pw_thread_loop*)1;
static gsr_pipewire_audio router;
static gsr_pipewire_audio_link_state channels[3];
static gsr_pipewire_audio_owned_link links[4];
static bool loss_queued, departure_queued, stalled;
static int requested_sync, delivered_sync;
static int link_attempts;
static bool overlapping;
static pthread_mutex_t loop_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t loop_changed = PTHREAD_COND_INITIALIZER;
static bool waiting[3], timed_out[3];

double fixture_clock(void) { return now; }
void pw_thread_loop_lock(struct pw_thread_loop *loop) {
    assert(loop == fake_loop);
    assert(pthread_mutex_lock(&loop_mutex) == 0);
}
void pw_thread_loop_unlock(struct pw_thread_loop *loop) {
    assert(loop == fake_loop);
    assert(pthread_mutex_unlock(&loop_mutex) == 0);
}
void pw_thread_loop_signal(struct pw_thread_loop *loop, bool wait) {
    assert(loop == fake_loop && !wait);
    assert(pthread_cond_broadcast(&loop_changed) == 0);
}
void gsr_audio_capture_lock_filter(gsr_audio_capture *capture) { (void)capture; }
void gsr_audio_capture_unlock_filter(gsr_audio_capture *capture) { (void)capture; }

static int fake_sync(struct pw_core *core, uint32_t id, int previous) {
    assert(core && id == PW_ID_CORE);
    return ++requested_sync;
}

static void *fake_create_link(void *data, const char *factory, const char *type,
        uint32_t version, const struct spa_dict *props, size_t user_data_size) {
    assert(!strcmp(factory, "link-factory") && !strcmp(type, PW_TYPE_INTERFACE_Link));
    assert(!strcmp(spa_dict_lookup(props, PW_KEY_LINK_OUTPUT_PORT), "11"));
    const char *input = spa_dict_lookup(props, PW_KEY_LINK_INPUT_PORT);
    assert(!strcmp(input, "21") || !strcmp(input, "22"));
    ++link_attempts;
    return NULL;
}

static const struct pw_core_methods core_methods = {
    PW_VERSION_CORE_METHODS,
    .create_object = fake_create_link,
};
static struct spa_interface fake_core = SPA_INTERFACE_INIT(PW_TYPE_INTERFACE_Core, PW_VERSION_CORE, &core_methods, NULL);

int pw_thread_loop_get_time(struct pw_thread_loop *loop, struct timespec *deadline, int64_t timeout) {
    assert(loop == fake_loop && timeout == SPA_NSEC_PER_SEC);
    *deadline = (struct timespec){.tv_sec = overlapping ? requested_sync + 1 : 1};
    return 0;
}

static void link_info(size_t index, enum pw_link_state state) {
    if(state == PW_LINK_STATE_NEGOTIATING)
        links[index].attempted_at = now;
    owned_link_info(&channels[index], &(struct pw_link_info){.state = state});
}

int pw_thread_loop_timed_wait_full(struct pw_thread_loop *loop, const struct timespec *deadline) {
    assert(loop == fake_loop);
    if(overlapping) {
        const int waiter = deadline->tv_sec;
        assert(waiter == 1 || waiter == 2);
        if(!waiting[waiter]) {
            waiting[waiter] = true;
            pw_thread_loop_signal(loop, false);
        }
        assert(pthread_cond_wait(&loop_changed, &loop_mutex) == 0);
        return timed_out[waiter] ? -ETIMEDOUT : 0;
    }
    assert(deadline->tv_sec == 1 && delivered_sync < requested_sync);
    if(stalled)
        return -ETIMEDOUT;
    if(departure_queued && !loss_queued) {
        registry_event_global_remove(&router, 1);
        departure_queued = false;
    }
    if(loss_queued) {
        link_info(1, PW_LINK_STATE_NEGOTIATING);
        loss_queued = false;
    }
    on_core_done_cb(&router, PW_ID_CORE, ++delivered_sync);
    return 0;
}

static gsr_pipewire_audio_requested_output output = {.name = "Music"};
static gsr_pipewire_audio_requested_link request = {
    .active = true, .route = GSR_DYNAMIC_AUDIO_ROUTE_STEM, .input_name = "Stem",
    .outputs = &output, .num_outputs = 1,
};
static gsr_pipewire_audio_port ports[] = {
    {.id = 21, .node_id = 2, .name = "input_FL"},
    {.id = 22, .node_id = 2, .name = "input_FR"},
    {.id = 11, .node_id = 1, .name = "output_FL"},
    {.id = 12, .node_id = 1, .name = "output_FR"},
    {.id = 13, .node_id = 1, .name = "output_RL"},
};
static gsr_pipewire_audio_node_binding binding = {.self = &router, .node_id = 1};

static void update_source(const char *app_name, const char *channel_count, const char *is_virtual) {
    const struct spa_dict_item properties[] = {
        {PW_KEY_NODE_NAME, "Stream"}, {PW_KEY_MEDIA_CLASS, "Stream/Output/Audio"}, {PW_KEY_NODE_VIRTUAL, is_virtual},
        {PW_KEY_AUDIO_CHANNELS, channel_count}, {PW_KEY_APP_NAME, app_name},
    };
    struct spa_dict props = SPA_DICT_INIT(properties, app_name ? 5 : 4);
    on_node_info_cb(&binding, &(struct pw_node_info){.change_mask = PW_NODE_CHANGE_MASK_PROPS, .props = &props});
}

static void update_properties(const char *app_name, const char *channel_count) {
    update_source(app_name, channel_count, "false");
}

static void install_link(size_t i, uint32_t input_port) {
    channels[i] = (gsr_pipewire_audio_link_state){.router = &router, .output_node_id = 1, .input_node_id = 2};
    links[i] = (gsr_pipewire_audio_owned_link){
        .output_port_id = 11 + i, .input_port_id = input_port, .output_node_id = 1, .input_node_id = 2,
        .state = &channels[i], .attempted_at = now,
    };
    owned_link_bound(&channels[i], 30 + i);
}

static void install_links(void) {
    router.owned_links = links;
    router.num_owned_links = 2;
    router.owned_links_capacity = sizeof(links) / sizeof(*links);
    install_link(0, 21);
    install_link(1, 22);
}

static void setup(bool mono) {
    router = (gsr_pipewire_audio){
        .dynamic_audio = true, .running = true, .thread_loop = fake_loop, .core = (struct pw_core*)&fake_core,
    };
    update_properties("Music", mono ? "1" : "2");
    gsr_pipewire_audio_add_node(&router, 2, "Stem", GSR_PIPEWIRE_AUDIO_NODE_TYPE_STREAM_INPUT, false, false);
    router.requested_links = &request;
    router.num_requested_links = 1;
    router.ports = ports;
    router.num_ports = 2;
    gsr_pipewire_audio_create_link(&router, &request);
    router.num_ports = mono ? 3 : 4;
    install_links();
    if(mono) {
        ports[2].name = "output_MONO";
        links[1].output_port_id = 11;
    }
}

static void make_ready(void) {
    link_info(0, PW_LINK_STATE_ACTIVE);
    link_info(1, PW_LINK_STATE_ACTIVE);
}

static bool inventory_rejected(const gsr_audio_inventory *inventory, const char *reason) {
    if(!gsr_audio_inventory_has_omissions(inventory))
        return false;
    assert(inventory->num_omitted == 1 && inventory->additional_omissions == 0);
    assert(!strcmp(inventory->omitted[0].reason, reason));
    return true;
}

static bool replay_rejected_with(double start, double end, const char *reason) {
    gsr_audio_inventory inventory = {0};
    recorder_collect_replay_route_omissions(start, end, &inventory, &router);
    return inventory_rejected(&inventory, reason);
}

static bool recording_rejected_with(gsr_recorder *recorder, double start, double end, const char *reason) {
    memset(&recorder->recording_inventory, 0, sizeof(recorder->recording_inventory));
    recorder->recording_wall_start = start;
    recorder->recording_wall_end = end;
    recorder_check_recording_routes(recorder);
    return inventory_rejected(&recorder->recording_inventory, reason);
}

static bool replay_rejected(double start, double end) {
    return replay_rejected_with(start, end, "route-unavailable");
}

static bool recording_rejected(gsr_recorder *recorder, double start, double end) {
    return recording_rejected_with(recorder, start, end, "route-unavailable");
}

static void assert_both(gsr_recorder *recorder, double start, double end, bool rejected) {
    const bool replay = replay_rejected(start, end);
    const bool recording = recording_rejected(recorder, start, end);
    assert(replay == rejected && recording == rejected);
}

static void write_choices(const char *choices) {
    FILE *file = fopen("overflow-choices.json", "w");
    assert(file && fputs(choices, file) >= 0 && fclose(file) == 0);
}

static void check_overflow_exclusion(gsr_recorder *recorder, bool live) {
    request.route = GSR_DYNAMIC_AUDIO_ROUTE_REMAINDER;
    router.num_active_stems = 1;
    router.num_ports = 3;
    ports[2].name = "output_MONO";
    router.num_owned_links = 0;
    router.stream_nodes[0].declared_channels = 1;
    router.stream_nodes[0].route_setup_since = 0.0;
    setenv("SHADOWLESS_AUDIO_APPS_FILE", "overflow-choices.json", 1);
    const char *excluded = "{\"MUSIC \\\"WORK\\\"\\u000a\":{\"game\":false,\"included\":false}}";

    if(!live) {
        request.active = false;
        write_choices(excluded);
        recorder_refresh_app_choices(recorder);
        request.active = true;
    }
    const int attempts = link_attempts;
    update_properties("Music \"work\"\n", "1");
    if(live) {
        assert(link_attempts == attempts + 2 && router.num_owned_links == 2);
        install_links();
        links[1].output_port_id = 11;
        make_ready();
        reconcile_dynamic_links(&router);
        assert(router.num_overflow_apps == 1);
        /* Leave a loss fence pending when the already-linked app is excluded. */
        now = 11;
        link_info(0, PW_LINK_STATE_NEGOTIATING);
        assert(router.stream_nodes[0].route_loss_sync);
        write_choices(excluded);
        recorder_refresh_app_choices(recorder);
    } else {
        assert(link_attempts == attempts && router.num_overflow_apps == 0);
    }

    assert(router.num_owned_links == 0);
    gsr_pipewire_audio_node *node = &router.stream_nodes[0];
    assert(!node->route_loss_sync && !node->missing_route_since);
    now = 12;
    update_properties("music \"WORK\"\n", "1");
    assert(gsr_pipewire_audio_route_failures(&router, true) == 0);
    assert_both(recorder, 12, 13, false);
    if(live)
        assert_both(recorder, 10.5, 11, true);
    assert(router.num_owned_links == 0);

    write_choices("{}");
    const int before_reinclude = link_attempts;
    recorder_refresh_app_choices(recorder);
    assert(link_attempts == before_reinclude + 2 && router.num_owned_links == 2);
    free(recorder->app_choices);
}

static void pump_syncs(void) {
    while(delivered_sync < requested_sync)
        on_core_done_cb(&router, PW_ID_CORE, ++delivered_sync);
}

static void *save_replay(void *data) {
    const bool expect_timeout = *(const bool*)data;
    assert(replay_rejected_with(10, now, "route-fence-failed") == expect_timeout);
    return NULL;
}

static void *save_recording(void *data) {
    gsr_recorder *recorder = data;
    assert(recording_rejected_with(recorder, 10, now, "route-fence-failed") == stalled);
    return NULL;
}

static void check_overlapping_saves(gsr_recorder *recorder, int timeout_waiter) {
    pthread_t threads[2];
    const bool replay_timeout = timeout_waiter == 1;
    stalled = timeout_waiter == 2;
    overlapping = true;
    make_ready();

    assert(pthread_create(&threads[0], NULL, save_replay, (void*)&replay_timeout) == 0);
    pw_thread_loop_lock(fake_loop);
    while(!waiting[1])
        assert(pthread_cond_wait(&loop_changed, &loop_mutex) == 0);
    pw_thread_loop_unlock(fake_loop);
    assert(pthread_create(&threads[1], NULL, save_recording, recorder) == 0);
    pw_thread_loop_lock(fake_loop);
    while(!waiting[2])
        assert(pthread_cond_wait(&loop_changed, &loop_mutex) == 0);
    assert(router.save_fences && router.save_fences->next && !router.save_fences->next->next);

    const int first = timeout_waiter ? timeout_waiter : 2;
    const int second = 3 - first;
    if(timeout_waiter) {
        timed_out[first] = true;
        pw_thread_loop_signal(fake_loop, false);
    } else {
        on_core_done_cb(&router, PW_ID_CORE, first);
    }
    pw_thread_loop_unlock(fake_loop);
    assert(pthread_join(threads[first - 1], NULL) == 0);
    pw_thread_loop_lock(fake_loop);
    assert(router.save_fences && router.save_fences->seq == second && !router.save_fences->next);
    if(timeout_waiter)
        on_core_done_cb(&router, PW_ID_CORE, first); /* Late reply for the departed waiter. */
    on_core_done_cb(&router, PW_ID_CORE, second);
    pw_thread_loop_unlock(fake_loop);
    assert(pthread_join(threads[second - 1], NULL) == 0);
    assert(!router.save_fences);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    const char *mode = argv[1];
    gsr_recorder *recorder = calloc(1, sizeof(*recorder));
    assert(recorder);
    recorder->spooling = true;
    recorder->pipewire_audio = &router;
    recorder->recording_wall_start = 10.0;
    recorder->recording_clock = gsr_recording_clock_create();
    assert(recorder->recording_clock);
    setup(!strcmp(mode, "mono") || !strcmp(mode, "declared-after-mono"));

    if(!strcmp(mode, "excluded-overflow") || !strcmp(mode, "live-excluded-overflow")) {
        check_overflow_exclusion(recorder, mode[0] == 'l');
    } else if(!strncmp(mode, "overlap-", 8)) {
        check_overlapping_saves(recorder, atoi(mode + 8));
    } else if(!strncmp(mode, "first-batch", 11)) {
        const bool early_fence = !strcmp(mode, "first-batch-early-fence");
        if(early_fence) {
            now = 10.2;
            gsr_pipewire_audio_checkpoint_routes(&router, now);
        }
        now = 10.3; /* Deliver native readiness at 10.1 and loss at 10.2 together. */
        make_ready();
        if(early_fence)
            pump_syncs();
        link_info(1, PW_LINK_STATE_NEGOTIATING);
        pump_syncs();
        assert_both(recorder, early_fence ? 10.125 : 10.15, early_fence ? 10.175 : 10.25, true);
    } else if(!strcmp(mode, "checkpoint")) {
        request.active = false;
        gsr_pipewire_audio_route_failures(&router, false);
        assert(requested_sync == 0);
        request.active = true;
        gsr_pipewire_audio_route_failures(&router, false);
        assert(requested_sync == 0);
        now = 10.25;
        make_ready();
        gsr_pipewire_audio_route_failures(&router, false);
        assert(requested_sync == 1);
        pump_syncs();
        gsr_pipewire_audio_route_failures(&router, false);
        assert(requested_sync == 1);
        now = 11;
        link_info(1, PW_LINK_STATE_NEGOTIATING);
        pump_syncs();
        gsr_pipewire_audio_route_failures(&router, false);
        assert(requested_sync == 2);
        recorder_set_clock_paused(recorder, true);
        assert(requested_sync == 3);
        pump_syncs();
        assert_both(recorder, 10.5, now, true);
        assert(requested_sync == 5);
    } else if(!strcmp(mode, "partial-stereo") || !strcmp(mode, "partial-unspecified")) {
        const bool stereo = !strcmp(mode, "partial-stereo");
        router.num_ports = 3;
        router.num_owned_links = 1;
        if(!stereo)
            update_properties("Music", "0");
        now = 10.125;
        link_info(0, PW_LINK_STATE_ACTIVE);
        now = 10.625;
        assert_both(recorder, 10.5, now, stereo);
    } else if(!strcmp(mode, "startup") || !strcmp(mode, "timeout") || !strcmp(mode, "retry") ||
            !strcmp(mode, "after-ready")) {
        if(!strcmp(mode, "timeout")) {
            now = 10.51;
            make_ready();
            assert(replay_rejected(10, now));
        } else if(!strcmp(mode, "retry")) {
            now = 10.2;
            link_info(0, PW_LINK_STATE_ACTIVE);
            links[0].attempted_at = 10.25;
            now = 10.349;
            owned_link_error(&channels[0], 0, -EIO, "first negotiation");
            assert(!replay_rejected(10, now));
            assert(link_attempts == 0);
            now = 10.351;
            gsr_pipewire_audio_route_failures(&router, false);
            assert(link_attempts == 1 && links[1].attempted_at == now && links[1].output_port_id == 11);
            install_links();
            make_ready();
            now = 10.51;
            assert(!replay_rejected(10, now));
        } else {
            now = 10.49;
            make_ready();
            if(!strcmp(mode, "after-ready"))
                assert(!replay_rejected(10, now));
            now = 10.51;
            if(!strcmp(mode, "after-ready")) {
                link_info(1, PW_LINK_STATE_NEGOTIATING);
                pump_syncs();
                assert(replay_rejected(10.5, now));
                assert(!replay_rejected(10.1, 10.3));
            } else {
                assert(!replay_rejected(10, now));
            }
        }
    } else {
        now = 10.125;
        make_ready();
        assert(!replay_rejected(10, now));
        if(!strncmp(mode, "departure", 9)) {
            now = 11;
            loss_queued = departure_queued = true;
            if(strstr(mode, "recording"))
                assert(!recording_rejected(recorder, 10.5, now));
            else
                assert(!replay_rejected(10.5, now));
            assert(!departure_queued && !gsr_pipewire_audio_get_node_by_id(&router, 1));
        } else if(!strncmp(mode, "queued", 6) || !strncmp(mode, "late", 4) || !strncmp(mode, "stall", 5)) {
            now = 11;
            gsr_pipewire_audio_route_failures(&router, false);
            pump_syncs();
            now = 11.25;
            loss_queued = !strncmp(mode, "queued", 6);
            stalled = !strncmp(mode, "stall", 5);
            const bool late = !strncmp(mode, "late", 4);
            if(late) {
                /* The modeled cut at 11.1 has no hardware timestamp in the
                   link event. Dispatch after the window ends at 11.2. */
                link_info(1, PW_LINK_STATE_NEGOTIATING);
                pump_syncs();
            }
            const double end = late ? 11.2 : now;
            const char *reason = stalled ? "route-fence-failed" : "route-unavailable";
            if(strstr(mode, "recording"))
                assert(recording_rejected_with(recorder, 11.05, end, reason));
            else
                assert(replay_rejected_with(11.05, end, reason));
            stalled = false;
            now = 11.5;
            make_ready();
            now = 12;
            assert(!replay_rejected(11.75, now));
            assert(!recording_rejected(recorder, 11.75, now));
        } else if(!strcmp(mode, "declared-after-mono")) {
            now = 11;
            update_properties("Music", "3");
            assert_both(recorder, 10.5, now, false);
            now = 12;
            ports[2].name = "output_FL";
            router.num_ports = 5;
            install_links();
            router.num_owned_links = 3;
            install_link(2, 21);
            make_ready();
            link_info(2, PW_LINK_STATE_ACTIVE);
            assert_both(recorder, 11.5, now, false);
            now = 13;
            ports[4].name = strdup(ports[4].name);
            registry_event_global_remove(&router, 13);
            pump_syncs();
            gsr_pipewire_audio_route_failures(&router, false);
            now = 14;
            assert_both(recorder, 13.5, now, true);
        } else if(!strcmp(mode, "port") || !strcmp(mode, "wrong-side") ||
                !strcmp(mode, "layout") || !strcmp(mode, "declared-layout")) {
            const bool layout = !strcmp(mode, "layout");
            const bool declared_layout = !strcmp(mode, "declared-layout");
            const bool wrong_side = !strcmp(mode, "wrong-side");
            now = 11;
            ports[3].name = strdup(ports[3].name);
            registry_event_global_remove(&router, 12);
            pump_syncs();
            assert(replay_rejected(10.5, now));
            now = 12;
            assert(replay_rejected(11.5, now));
            assert(recording_rejected(recorder, 11.5, now));
            if(layout) {
                ports[2].name = "output_MONO";
            } else if(declared_layout) {
                ports[2].name = "output_FC";
            } else {
                ports[3].name = wrong_side ? "output_RL" : "output_FR";
                router.num_ports = 4;
            }
            install_links();
            if(layout || declared_layout)
                links[1].output_port_id = 11;
            if(wrong_side)
                links[1].input_port_id = 21;
            if(declared_layout)
                update_properties("Music", "1");
            link_info(0, PW_LINK_STATE_ACTIVE);
            now = 12.125;
            assert_both(recorder, 12.0625, now, true);
            link_info(1, PW_LINK_STATE_ACTIVE);
            now = 13;
            assert_both(recorder, 12.5, now, wrong_side);
            if(wrong_side) {
                ports[3].name = "output_FR";
                install_links();
                make_ready();
                now = 14;
                assert_both(recorder, 13.5, now, false);
            }
        } else if(!strncmp(mode, "virtual", 7)) {
            const bool outage = strcmp(mode, "virtual-healthy") != 0;
            if(outage) {
                now = 11;
                link_info(1, PW_LINK_STATE_NEGOTIATING);
                pump_syncs();
                assert_both(recorder, 10.5, now, true);
            }
            now = 12;
            if(!strcmp(mode, "virtual-waiting-stem"))
                update_properties("Awaiting Stem", "2");
            update_source("Music", "2", "true");
            assert(router.num_owned_links == 0);
            now = 13;
            assert_both(recorder, 12.5, now, false);
            assert_both(recorder, 10.5, 11.5, outage);
        } else if(!strcmp(mode, "rename") || !strcmp(mode, "reclassify")) {
            now = 11;
            const bool rename = !strcmp(mode, "rename");
            update_properties(rename ? "New Music" : NULL, "2");
            now = 11.5;
            assert(replay_rejected(11.1, now));
            assert(recording_rejected(recorder, 11.1, now));
            if(rename)
                output.name = "New Music";
            else
                request.route = GSR_DYNAMIC_AUDIO_ROUTE_REMAINDER;
            install_links();
            make_ready();
            now = 12;
            assert(!replay_rejected(11.75, now));
            assert(!recording_rejected(recorder, 11.75, now));
        } else if(!strcmp(mode, "mono")) {
            struct spa_dict empty = {0};
            now = 11;
            on_node_info_cb(&binding, &(struct pw_node_info){
                .change_mask = PW_NODE_CHANGE_MASK_STATE, .state = PW_NODE_STATE_RUNNING, .props = &empty,
            });
            assert(!strcmp(router.stream_nodes[0].name, "Music") && router.num_owned_links == 2);
            assert(!replay_rejected(10, now));
        } else {
            now = 11;
            recorder_set_clock_paused(recorder, true);
            pump_syncs(); /* The pause-edge checkpoint sees healthy links. */
            now = 11.5;
            link_info(1, PW_LINK_STATE_NEGOTIATING);
            const bool two_pauses = !strcmp(mode, "between-pauses");
            if(two_pauses || !strcmp(mode, "cross-resume")) {
                now = 12;
                recorder_set_clock_paused(recorder, false);
            }
            if(two_pauses) {
                now = 13;
                recorder_set_clock_paused(recorder, true);
                pump_syncs();
            }
            now = two_pauses ? 13.25 : 12.25;
            if(strcmp(mode, "stop-paused"))
                make_ready();
            if(!strcmp(mode, "paused")) {
                now = 12.5;
                recorder_set_clock_paused(recorder, false);
            }
            now = two_pauses ? 14 : 13;
            assert(recording_rejected(recorder, 10, now) == (two_pauses || !strcmp(mode, "cross-resume")));
            assert(replay_rejected(11.6, 12));
        }
    }

    gsr_recording_clock_destroy(recorder->recording_clock);
    prune_replay_route_failures(&router, DBL_MAX);
    for(size_t i = 0; i < router.num_stream_nodes; ++i)
        free(router.stream_nodes[i].name);
    free(router.stream_nodes);
    free(recorder);
}
