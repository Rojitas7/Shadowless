/* Deterministic PulseAudio I/O for the production managed microphone reader. */
#include "recorder/audio_input.c"
#include <assert.h>
#include <math.h>

enum { FRAME_BYTES = 3840 };
static const char source[] = "synthetic-source";
static pa_buffer_attr requested;
static int64_t now_us;
static int timeout_us;
static size_t fragment_index;
static uint8_t pcm[2 * FRAME_BYTES];
static const struct {
    int64_t arrival_us;
    size_t offset;
    size_t length;
} fragments[] = {
    {2000, 0, 1280},
    {6000, 1280, 2560},
    {6000, FRAME_BYTES, FRAME_BYTES},
};

double clock_get_monotonic_seconds(void) {
    return now_us / 1000000.0;
}

pa_stream *pa_stream_new_with_proplist(pa_context *context, const char *name, const pa_sample_spec *samples,
        const pa_channel_map *map, pa_proplist *props) {
    (void)context; (void)name; (void)samples; (void)map; (void)props;
    return (pa_stream*)&requested;
}

int pa_stream_connect_record(pa_stream *stream, const char *device, const pa_buffer_attr *attr, pa_stream_flags_t flags) {
    assert(stream && strcmp(device, source) == 0);
    assert(flags & PA_STREAM_ADJUST_LATENCY);
    requested = *attr;
    return 0;
}

pa_context_state_t pa_context_get_state(const pa_context *context) {
    assert(context);
    return PA_CONTEXT_READY;
}

pa_stream_state_t pa_stream_get_state(const pa_stream *stream) {
    assert(stream);
    return PA_STREAM_READY;
}

const char *pa_stream_get_device_name(const pa_stream *stream) {
    assert(stream);
    return source;
}

uint32_t pa_stream_get_device_index(const pa_stream *stream) {
    assert(stream);
    return 1;
}

int pa_mainloop_iterate(pa_mainloop *loop, int block, int *retval) {
    assert(loop && !block && !retval);
    return 0;
}

int pa_mainloop_prepare(pa_mainloop *loop, int timeout) {
    assert(loop && timeout >= 0);
    timeout_us = timeout;
    return 0;
}

int pa_mainloop_poll(pa_mainloop *loop) {
    assert(loop);
    const int64_t deadline = now_us + timeout_us;
    if(fragment_index < sizeof(fragments) / sizeof(fragments[0]) &&
            fragments[fragment_index].arrival_us < deadline) {
        now_us = fragments[fragment_index].arrival_us;
        return 1;
    }
    now_us = deadline;
    return 0;
}

int pa_mainloop_dispatch(pa_mainloop *loop) {
    assert(loop);
    return 0;
}

int pa_stream_peek(pa_stream *stream, const void **data, size_t *length) {
    assert(stream);
    if(fragment_index < sizeof(fragments) / sizeof(fragments[0]) &&
            fragments[fragment_index].arrival_us <= now_us) {
        *data = pcm + fragments[fragment_index].offset;
        *length = fragments[fragment_index].length;
    } else {
        *data = NULL;
        *length = 0;
    }
    return 0;
}

int pa_stream_drop(pa_stream *stream) {
    assert(stream);
    ++fragment_index;
    return 0;
}

int pa_stream_get_latency(pa_stream *stream, pa_usec_t *latency, int *negative) {
    assert(stream);
    *latency = 4000;
    *negative = 0;
    return 0;
}

int main(int argc, char **argv) {
    gsr_microphone_capture *mic = calloc(1, sizeof(*mic) + FRAME_BYTES);
    assert(mic);
    mic->loop = (pa_mainloop*)&now_us;
    mic->context = (pa_context*)&now_us;
    mic->selected_source = source;
    mic->samples = (pa_sample_spec){.format = PA_SAMPLE_S32LE, .rate = 48000, .channels = 2};
    mic->chunk_size = FRAME_BYTES;
    mic->source_index = 1;
    mic->subscribed = true;
    snprintf(mic->opening_source, sizeof(mic->opening_source), "%s", source);
    assert(microphone_connect_stream(mic, source));

    if(argc == 2 && strcmp(argv[1], "attributes") == 0) {
        printf("%u %u\n", requested.maxlength, requested.fragsize);
        free(mic);
        return 0;
    }

    memset(pcm, 0x5a, FRAME_BYTES);
    memset(pcm + FRAME_BYTES, 0x2b, FRAME_BYTES);
    const void *chunk = NULL;
    double latency = 0.0;
    bool connected = false;
    assert(gsr_microphone_capture_read(mic, &chunk, &latency, &connected));
    assert(connected && fabs(latency - 0.004) < 0.000001);
    assert(now_us == 6000 && memcmp(chunk, pcm, FRAME_BYTES) == 0);
    assert(gsr_microphone_capture_read(mic, &chunk, &latency, &connected));
    assert(now_us == 6000 && memcmp(chunk, pcm + FRAME_BYTES, FRAME_BYTES) == 0);
    assert(!gsr_microphone_capture_read(mic, &chunk, &latency, &connected));
    assert(connected && now_us >= 16000 && now_us <= 16001);
    free(mic);
}
