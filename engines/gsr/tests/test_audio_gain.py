"""Exercise the recorder's real PCM gain and mixed-source counting without hardware."""
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import unittest

ENGINE = Path(os.environ["SHADOWLESS_GSR_SRC"]) if os.environ.get("SHADOWLESS_GSR_SRC") else None


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class RecordingAudioGainTests(unittest.TestCase):
    def run_fixture(self, source, files=(), packages=(), args=()):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            (path / "fixture.c").write_text(source)
            flags = shlex.split(subprocess.check_output(
                ["pkg-config", "--cflags", "--libs", *packages], text=True
            )) if packages else []
            subprocess.run(
                ["cc", "-Wall", "-Wextra", "-Werror", "-ffunction-sections", "-fdata-sections",
                 "-Wl,--gc-sections", "-I", str(ENGINE / "include"), "-I", str(ENGINE / "src"),
                 str(path / "fixture.c"), *(str(ENGINE / name) for name in files),
                 *flags, "-lm", "-o", str(path / "fixture")], check=True, timeout=20
            )
            subprocess.run([str(path / "fixture"), *(str(path / name) for name in args)],
                           check=True, timeout=10)

    def test_mixed_application_and_microphone_have_independent_capture_inputs(self):
        source = r'''
#include "recorder/audio_input.h"
#include <assert.h>
int main(void) {
    gsr_audio_input inputs[3] = {0};
    inputs[0].type = GSR_AUDIO_INPUT_TYPE_APPLICATION;
    inputs[1].type = GSR_AUDIO_INPUT_TYPE_APPLICATION;
    inputs[2].type = GSR_AUDIO_INPUT_TYPE_DEVICE;
    gsr_merged_audio_inputs track = {0}; track.items = inputs; track.num_items = 3;
    /* The helper counts independent capture inputs; only dynamic mode uses it to choose amix (recorder.c). */
    assert(gsr_audio_inputs_num_capture_sources(&track) == 2);
    /* Stock amix rule: devices only. */
    assert(!gsr_audio_inputs_should_use_amix(&track));
    track.num_items = 2;
    assert(gsr_audio_inputs_num_capture_sources(&track) == 1);
    assert(!gsr_audio_inputs_should_use_amix(&track));
    inputs[0].type = GSR_AUDIO_INPUT_TYPE_DEVICE;
    assert(gsr_audio_inputs_num_capture_sources(&track) == 2);
    assert(!gsr_audio_inputs_should_use_amix(&track));
    inputs[1].type = GSR_AUDIO_INPUT_TYPE_DEVICE;
    assert(gsr_audio_inputs_num_capture_sources(&track) == 2);
    return 0;
}
'''
        self.run_fixture(source, files=("src/recorder/audio_input.c",))

    def test_gain_mute_boost_and_invalid_updates(self):
        source = r'''
#include "recorder/audio_gain.h"
#include <assert.h>
#include <unistd.h>
int main(int argc, char **argv) {
    assert(argc == 2);
    gsr_audio_gains gains = {1.0, 1.0, 1.0, 1.0};
    FILE *file = fopen(argv[1], "w"); assert(file);
    fputs("0.25 5\n", file); fclose(file);
    assert(gsr_audio_gain_read(argv[1], &gains));
    assert(gains.system == 0.25 && gains.microphone == 5.0);
    float left[] = {0.8f, -0.4f}, right[] = {0.4f, -0.8f};
    AVFrame frame = {0}; frame.format = AV_SAMPLE_FMT_FLTP;
    frame.nb_samples = 2; frame.ch_layout.nb_channels = 2;
    uint8_t *planes[] = {(uint8_t*)left, (uint8_t*)right}; frame.extended_data = planes;
    gsr_audio_gain_apply(&frame, gains.system);
    assert(fabs(left[0] - 0.2f) < 0.00001 && fabs(right[1] + 0.2f) < 0.00001);
    gsr_audio_gain_apply(&frame, 0.0);
    assert(left[0] == 0 && left[1] == 0 && right[0] == 0 && right[1] == 0);
    int16_t samples[] = {20000, -20000, 1000, -1000};
    frame.format = AV_SAMPLE_FMT_S16; planes[0] = (uint8_t*)samples;
    gsr_audio_gain_apply(&frame, gains.microphone);
    assert(samples[0] == 32767 && samples[1] == -32768 && samples[2] == 5000 && samples[3] == -5000);
    int32_t wide[] = {1000000000, -1000000000, 100, -100};
    frame.format = AV_SAMPLE_FMT_S32; planes[0] = (uint8_t*)wide;
    gsr_audio_gain_apply(&frame, gains.microphone);
    assert(wide[0] == INT32_MAX && wide[1] == INT32_MIN && wide[2] == 500 && wide[3] == -500);
    float interleaved[] = {0.8f, -0.8f, 0.4f, -0.4f};
    frame.format = AV_SAMPLE_FMT_FLT; planes[0] = (uint8_t*)interleaved;
    gsr_audio_gain_apply(&frame, gains.system);
    assert(fabs(interleaved[0] - 0.2f) < 0.00001 && fabs(interleaved[3] + 0.1f) < 0.00001);
    file = fopen(argv[1], "w"); fputs("nan 1\n", file); fclose(file);
    assert(!gsr_audio_gain_read(argv[1], &gains));
    assert(gains.system == 0.25 && gains.microphone == 5.0);
    file = fopen(argv[1], "w"); fputs("1\n", file); fclose(file);
    assert(!gsr_audio_gain_read(argv[1], &gains));
    file = fopen(argv[1], "w"); fputs("-1 20\n", file); fclose(file);
    assert(!gsr_audio_gain_read(argv[1], &gains));
    assert(gains.game == 1.0 && gains.music == 1.0);
    file = fopen(argv[1], "w"); fputs("0.25 5 0.4 0\n", file); fclose(file);
    assert(gsr_audio_gain_read(argv[1], &gains));
    assert(gsr_audio_role_gain("PC", true, false, false, false, &gains) == 0.25);
    assert(gsr_audio_role_gain("Game", true, false, false, false, &gains) == 0.4);
    assert(gsr_audio_role_gain("Music", true, false, false, false, &gains) == 0.0);
    assert(gsr_audio_role_gain("Microphone", true, true, false, false, &gains) == 5.0);
    assert(gsr_audio_role_gain("Game", false, false, false, false, &gains) == 0.25);
    assert(gsr_audio_role_gain("Game", false, true, false, false, &gains) == 5.0);
    assert(gsr_audio_role_gain("App: Game name", false, false, true, true, &gains) == 0.4);
    assert(gsr_audio_role_gain("App: Game name", false, false, true, false, &gains) == 0.25);
    assert(gsr_audio_role_gain("Music", true, false, true, false, &gains) == 0.25);
    file = fopen(argv[1], "w"); fputs("0.25 5 0.4\n", file); fclose(file);
    assert(!gsr_audio_gain_read(argv[1], &gains));
    file = fopen(argv[1], "w"); fputs("0.25 5 2 0.8\n", file); fclose(file);
    assert(!gsr_audio_gain_read(argv[1], &gains));
    assert(gains.game == 0.4 && gains.music == 0.0);
    unlink(argv[1]); assert(!gsr_audio_gain_read(argv[1], &gains));
    return 0;
}
'''
        self.run_fixture(source, packages=("libavutil",), args=("levels",))

    def test_gain_read_with_dsp_accepts_optional_strict_mic_dsp_line(self):
        self.run_fixture(r'''
#include "recorder/audio_gain.h"
#include <assert.h>

static void write_levels(const char *path, const char *data) {
    FILE *file = fopen(path, "wb");
    assert(file && fputs(data, file) >= 0 && fclose(file) == 0);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    gsr_audio_gains gains = {1, 1, 1, 1};
    gsr_mic_dsp_config dsp = {true, false, -30};

    write_levels(argv[1], "0.5 2\n");
    assert(gsr_audio_gain_read_with_dsp(argv[1], &gains, &dsp));
    assert(gains.system == 0.5 && gains.microphone == 2.0);
    assert(!dsp.ns_enabled && dsp.auto_sens && dsp.sens_db == -45);

    write_levels(argv[1], "0.4 1.5 0.3 0.2\nmic_dsp 1 0 -38\n");
    assert(gsr_audio_gain_read_with_dsp(argv[1], &gains, &dsp));
    assert(gains.system == 0.4 && gains.microphone == 1.5 && gains.game == 0.3 && gains.music == 0.2);
    assert(dsp.ns_enabled && !dsp.auto_sens && dsp.sens_db == -38);

    const char *bad[] = {
        "1 1\n\n",
        "1 1\nother 1 0 -40\n",
        "1 1\nmic_dsp 2 0 -40\n",
        "1 1\nmic_dsp 3 0 -40\n",
        "1 1\nmic_dsp 1 2 -40\n",
        "1 1\nmic_dsp 1 0 -61\n",
        "1 1\nmic_dsp 1 0 1\n",
        "1 1\nmic_dsp 1 0 -40 extra\n",
        "1 1\nmic_dsp 1 0 -40\nmic_dsp 0 1 -45\n",
    };
    for(size_t i = 0; i < sizeof(bad) / sizeof(bad[0]); ++i) {
        write_levels(argv[1], bad[i]);
        assert(!gsr_audio_gain_read_with_dsp(argv[1], &gains, &dsp));
        assert(dsp.ns_enabled && !dsp.auto_sens && dsp.sens_db == -38);
    }
    return 0;
}
''', packages=("libavutil",), args=("levels",))

    def test_levels_file_is_bounded_transactional_and_rate_limited(self):
        self.run_fixture(r'''
#include "recorder/audio_gain.h"
#include <assert.h>
#include <sys/stat.h>
#include <unistd.h>

static void write_levels(const char *path, const char *data, size_t size) {
    FILE *file = fopen(path, "wb");
    assert(file && fwrite(data, 1, size, file) == size);
    assert(fclose(file) == 0);
}

int main(int argc, char **argv) {
    assert(argc == 3);
    gsr_audio_gain_cache cache = {.gains = {1, 1, 1, 1}};
    const char initial[] = "0.5 10 0.75 0.25\n";
    write_levels(argv[1], initial, sizeof(initial) - 1);
    gsr_audio_gain_refresh(&cache, argv[1], 10.0);
    assert(cache.gains.system == 0.5);

    const char replacement[] = "0.25 2\r\n";
    write_levels(argv[2], replacement, sizeof(replacement) - 1);
    assert(rename(argv[2], argv[1]) == 0);
    gsr_audio_gain_refresh(&cache, argv[1], 10.059);
    assert(cache.gains.system == 0.5);
    gsr_audio_gain_refresh(&cache, argv[1], 10.061);
    assert(cache.gains.system == 0.25 && cache.gains.microphone == 2.0);
    assert(cache.gains.game == 1.0 && cache.gains.music == 1.0);

    const char *invalid[] = {
        "", "1 2 garbage\n", "1 2 0.3 0.4 garbage\n", "1 2 0.3 0.4 5\n",
        "1\n2\n", "1 2 0.3 0.4\n\n", "1+2\n", "1e900 2\n", "1 inf\n",
        "1 10.0001\n", "1.001 2\n", "1 2 -0.1 1\n", "1 2 0 1.001\n"
    };
    for(size_t i = 0; i < sizeof(invalid) / sizeof(invalid[0]); ++i) {
        write_levels(argv[1], invalid[i], strlen(invalid[i]));
        assert(!gsr_audio_gain_read(argv[1], &cache.gains));
        assert(cache.gains.system == 0.25 && cache.gains.microphone == 2.0);
    }

    const char embedded_nul[] = "1 2\0bad\n";
    write_levels(argv[1], embedded_nul, sizeof(embedded_nul) - 1);
    assert(!gsr_audio_gain_read(argv[1], &cache.gains));
    char oversized[300];
    memset(oversized, ' ', sizeof(oversized));
    memcpy(oversized, "1 2", 3);
    write_levels(argv[1], oversized, sizeof(oversized));
    assert(!gsr_audio_gain_read(argv[1], &cache.gains));
    assert(unlink(argv[1]) == 0);
    assert(!gsr_audio_gain_read(argv[1], &cache.gains));
    assert(mkfifo(argv[1], 0600) == 0);
    assert(!gsr_audio_gain_read(argv[1], &cache.gains));
    assert(!gsr_audio_gain_read(NULL, &cache.gains));
    assert(cache.gains.system == 0.25 && cache.gains.microphone == 2.0);
    return 0;
}
''', packages=("libavutil",), args=("levels", "levels.new"))

    def test_microphone_configuration_and_stream_transitions(self):
        self.run_fixture(r'''
#include "recorder/audio_input.h"
#include "recorder/audio_input.c"
#include <assert.h>

static int event_count;
static void check_event(gsr_log_level level, const char *message, void *userdata) {
    (void)userdata;
    assert(level == GSR_LOG_LEVEL_INFO);
    const char *expected[] = {
        "shadowless-audio-mic: {\"state\":\"lost\",\"source\":\"A\\\"\\n\"}",
        "shadowless-audio-mic: {\"state\":\"restored\",\"source\":\"B\"}",
    };
    assert(event_count < 2 && strcmp(message, expected[event_count++]) == 0);
}

int main(void) {
    const gsr_audio_input device = {.name = "alsa_input.usb"};
    const gsr_audio_input alias = {.name = "default_input"};
    const gsr_audio_input app = {.name = "alsa_input.usb", .type = GSR_AUDIO_INPUT_TYPE_APPLICATION};
    assert(gsr_audio_input_microphone_mode(&device, "alsa_input.usb", "0") == GSR_MICROPHONE_SELECTED);
    assert(gsr_audio_input_microphone_mode(&device, "alsa_input.usb", "1") == GSR_MICROPHONE_DEFAULT);
    assert(gsr_audio_input_microphone_mode(&alias, "default_input", NULL) == GSR_MICROPHONE_DEFAULT);
    assert(gsr_audio_input_microphone_mode(&alias, "alsa_input.usb", "1") == GSR_MICROPHONE_DISABLED);
    assert(gsr_audio_input_microphone_mode(&device, "other", "1") == GSR_MICROPHONE_DISABLED);
    assert(gsr_audio_input_microphone_mode(&device, NULL, "1") == GSR_MICROPHONE_DISABLED);
    assert(gsr_audio_input_microphone_mode(&app, "alsa_input.usb", "1") == GSR_MICROPHONE_DISABLED);

    assert(microphone_stream_action("A", "A", 1, 1, PA_STREAM_READY, false) == MIC_STREAM_READ);
    assert(microphone_stream_action("A", "A", 1, 1, PA_STREAM_CREATING, false) == MIC_STREAM_WAIT);
    assert(microphone_stream_action("A", "A", 1, 1, PA_STREAM_CREATING, true) == MIC_STREAM_REOPEN);
    assert(microphone_stream_action("A", "A", 1, 1, PA_STREAM_FAILED, false) == MIC_STREAM_REOPEN);
    assert(microphone_stream_action("B", "A", 1, 1, PA_STREAM_READY, false) == MIC_STREAM_REOPEN);
    assert(microphone_stream_action("A", "A", PA_INVALID_INDEX, 1, PA_STREAM_READY, false) == MIC_STREAM_REOPEN);
    assert(microphone_stream_action("A", "A", 1, 2, PA_STREAM_READY, false) == MIC_STREAM_REOPEN);

    gsr_log_set_handler(check_event, NULL);
    gsr_microphone_capture mic = {.selected_source = "A\"\n", .source_index = 1, .chunk_offset = 8};
    microphone_subscribe_cb(NULL, PA_SUBSCRIPTION_EVENT_SOURCE | PA_SUBSCRIPTION_EVENT_REMOVE, 2, &mic);
    assert(mic.source_index == 1);
    microphone_subscribe_cb(NULL, PA_SUBSCRIPTION_EVENT_SOURCE | PA_SUBSCRIPTION_EVENT_REMOVE, 1, &mic);
    assert(mic.source_index == PA_INVALID_INDEX);
    microphone_lost(&mic, 2.0);
    assert(mic.retry_at == 2.5 && mic.chunk_offset == 0);
    microphone_lost(&mic, 3.0);
    mic.follow_default = true;
    snprintf(mic.opening_source, sizeof(mic.opening_source), "%s", "B");
    microphone_report(&mic, MIC_RESTORED);
    microphone_report(&mic, MIC_RESTORED);
    assert(event_count == 2);
    return 0;
}
''', files=("src/log.c", "src/json.c"), packages=("libpulse",))

    def test_disconnected_microphone_pads_only_elapsed_frames(self):
        self.run_fixture(r'''
#include "recorder/audio_capture.c"
#include <assert.h>

int main(void) {
    const int frame_size = 1024;
    assert(audio_device_get_num_missing_frames(-1, frame_size, false, false, true) == 0);
    assert(audio_device_get_num_missing_frames(1023, frame_size, false, false, true) == 0);
    assert(audio_device_get_num_missing_frames(1024, frame_size, false, false, true) == 1);
    assert(audio_device_get_num_missing_frames(3073, frame_size, false, false, true) == 3);
    assert(audio_device_get_num_missing_frames(3073, frame_size, true, true, false) == 2);
    assert(audio_device_get_num_missing_frames(3073, frame_size, false, true, false) == 0);
    assert(audio_device_get_num_missing_frames(0, frame_size, false, false, false) == 1);
    return 0;
}
''', packages=("libavcodec", "libavfilter", "libavutil", "libswresample"))


if __name__ == '__main__':
    unittest.main()


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class ExcludedApplicationTests(unittest.TestCase):
    """An excluded application's PCM must never be encoded (patch 0414)."""

    def test_capture_loop_zeroes_excluded_stems_before_sending(self):
        loop = (ENGINE / "src/recorder/audio_capture.c").read_text()
        gate = loop.index("if(track->dynamic_source && !atomic_load(&track->included))")
        self.assertIn("gain = 0.0;", loop[gate:gate + 120])
        # The gate is applied after every gain source and before the frames are sent to the encoder.
        self.assertLess(loop.index("gsr_audio_role_gain(track->name"), gate)
        self.assertLess(gate, loop.index("audio_device_send_resampled_frames(self, track, device, &resampler, gain"))
        header = (ENGINE / "include/recorder/audio_capture.h").read_text()
        self.assertIn("atomic_bool included;", header)
        recorder = (ENGINE / "src/recorder/recorder.c").read_text()
        self.assertIn("atomic_store(&track->included, included);", recorder)
        self.assertNotIn("track->included = included;", recorder)

    def test_zero_gain_is_exact_silence_for_every_sample_format(self):
        source = r'''
#include "recorder/audio_gain.h"
#include <assert.h>
#include <libavutil/frame.h>
static void check(enum AVSampleFormat format) {
    AVFrame *frame = av_frame_alloc();
    frame->format = format; frame->nb_samples = 64; frame->ch_layout = (AVChannelLayout)AV_CHANNEL_LAYOUT_STEREO;
    assert(av_frame_get_buffer(frame, 0) == 0);
    const int planes = av_sample_fmt_is_planar(format) ? 2 : 1;
    const int size = 64 * (planes == 2 ? 1 : 2) * av_get_bytes_per_sample(format);
    for(int p = 0; p < planes; ++p) for(int i = 0; i < size; ++i) frame->data[p][i] = (uint8_t)(0x3d + i);
    gsr_audio_gain_apply(frame, 0.0);
    const int bytes = av_get_bytes_per_sample(format), count = size / bytes;
    for(int p = 0; p < planes; ++p) for(int i = 0; i < count; ++i) {
        const uint8_t *sample = frame->data[p] + i * bytes;
        /* -0.0f is silence too; integer formats must be exactly zero. */
        if(format == AV_SAMPLE_FMT_FLT || format == AV_SAMPLE_FMT_FLTP) assert(((const float*)frame->data[p])[i] == 0.0f);
        else for(int b = 0; b < bytes; ++b) assert(sample[b] == 0);
    }
    av_frame_free(&frame);
}
int main(void) {
    check(AV_SAMPLE_FMT_FLT); check(AV_SAMPLE_FMT_FLTP); check(AV_SAMPLE_FMT_S16); check(AV_SAMPLE_FMT_S32);
    return 0;
}
'''
        RecordingAudioGainTests.run_fixture(self, source, packages=("libavutil",))

    def _run_dfn_fixture(self, source):
        repo_root = Path(__file__).resolve().parents[3]
        dfn_lib = repo_root / "target/release/libshadowless_dfn.a"
        self.assertTrue(dfn_lib.is_file(), f"missing {dfn_lib}; build with cargo build --release -p shadowless-dfn")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            (path / "fixture.c").write_text(source)
            flags = shlex.split(subprocess.check_output(
                ["pkg-config", "--cflags", "--libs", "libavutil", "libswresample"], text=True
            ))
            subprocess.run(
                ["cc", "-O2", "-ffunction-sections", "-fdata-sections", "-Wl,--gc-sections",
                 "-I", str(ENGINE / "include"), "-I", str(ENGINE / "src"),
                 str(path / "fixture.c"),
                 str(ENGINE / "src/recorder/audio_mic_dsp.c"),
                 str(ENGINE / "src/log.c"),
                 str(dfn_lib),
                 *flags, "-lm", "-ldl", "-lpthread", "-o", str(path / "fixture")],
                check=True, timeout=60
            )
            res = subprocess.run([str(path / "fixture")], capture_output=True, text=True, timeout=120)
            print(res.stderr, end="")
            self.assertEqual(res.returncode, 0, res.stderr)

    def test_dfn3_acoustic_benchmark_cpu_and_gate(self):
        """Exercise real audio_mic_dsp.c + DeepFilterNet3_ll on room noise, isolated/overlapping keyboard hits, gate, lazy lifecycle, and CPU."""
        source = r"""
#include "recorder/audio_mic_dsp.h"
#include <libavutil/channel_layout.h>
#include <libavutil/frame.h>
#include <libavutil/samplefmt.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static uint32_t g_rng = 0x51a7c3d9u;
static float next_white(void) {
    g_rng = g_rng * 1664525u + 1013904223u;
    return ((float)(int32_t)g_rng) / 2147483648.0f;
}

static double db_energy(double sum, int count) {
    return count > 0 ? 10.0 * log10(sum / (double)count + 1e-18) : -180.0;
}

static double db_amp(double peak) {
    return peak > 1e-9 ? 20.0 * log10(peak) : -180.0;
}

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static void write_stereo(AVFrame *f, int n, const float *l, const float *r) {
    if (f->format == AV_SAMPLE_FMT_S16) {
        int16_t *d = (int16_t *)f->extended_data[0];
        for (int i = 0; i < n; ++i) {
            d[i * 2 + 0] = (int16_t)lrintf(fmaxf(-1.0f, fminf(1.0f, l[i])) * 32767.0f);
            d[i * 2 + 1] = (int16_t)lrintf(fmaxf(-1.0f, fminf(1.0f, r[i])) * 32767.0f);
        }
    } else if (f->format == AV_SAMPLE_FMT_FLTP) {
        float *dl = (float *)f->extended_data[0];
        float *dr = (float *)f->extended_data[1];
        for (int i = 0; i < n; ++i) { dl[i] = l[i]; dr[i] = r[i]; }
    }
}

static void read_stereo(const AVFrame *f, int n, float *l, float *r) {
    if (f->format == AV_SAMPLE_FMT_S16) {
        const int16_t *d = (const int16_t *)f->extended_data[0];
        for (int i = 0; i < n; ++i) {
            l[i] = (float)d[i * 2 + 0] / 32768.0f;
            r[i] = (float)d[i * 2 + 1] / 32768.0f;
        }
    } else if (f->format == AV_SAMPLE_FMT_FLTP) {
        const float *dl = (const float *)f->extended_data[0];
        const float *dr = (const float *)f->extended_data[1];
        for (int i = 0; i < n; ++i) { l[i] = dl[i]; r[i] = dr[i]; }
    }
}

static float keyboard_click_sample(double local, int k, float w) {
    const float amp = (k % 2 == 0) ? 0.45f : 0.28f; /* ~ -6.9 dB and -11.1 dB peak */
    if (local < 0.0 || local >= 0.030) return 0.0f;
    const float broadband = (local < 0.012)
        ? amp * 0.70f * w * expf(-(float)(local / 0.003))
        : 0.0f;
    const float thump = amp * 0.65f * (
        0.6f * sinf(2.0f * 3.14159265f * 75.0f * (float)local) +
        0.4f * sinf(2.0f * 3.14159265f * 120.0f * (float)local)
    ) * expf(-(float)(local / 0.012));
    return broadband + thump;
}

static float voice_sample(double t) {
    if (t < 2.5 || t >= 4.1) return 0.0f;
    const double vt = t - 2.5;
    const float syll = 0.78f + 0.22f * sinf(2.0f * 3.14159265f * 3.5f * (float)vt);
    const float f0 = 195.0f + 12.0f * sinf(2.0f * 3.14159265f * 1.4f * (float)vt);
    return syll * (
        0.14f * sinf(2.0f * 3.14159265f * f0 * (float)vt) +
        0.12f * sinf(2.0f * 3.14159265f * 2.0f * f0 * (float)vt) +
        0.08f * sinf(2.0f * 3.14159265f * 3.0f * f0 * (float)vt) +
        0.05f * sinf(2.0f * 3.14159265f * 5.0f * f0 * (float)vt) +
        0.03f * sinf(2.0f * 3.14159265f * 8.0f * f0 * (float)vt)
    );
}

typedef struct {
    double noise_e[2], pre_click_e[2], post_click_e[2], voice_e[2], ov_click_e[2];
    int noise_n, pre_click_n, post_click_n, voice_n, ov_click_n;
    double win_e[40];
    int win_n[40];
    double peak[2];
} metrics;

static metrics run_stream(
    enum AVSampleFormat fmt, int sr, int frame_size,
    bool ns_enabled, bool auto_sens, int sens_db,
    bool include_ov_clicks, bool include_voice
) {
    gsr_mic_dsp *dsp = gsr_mic_dsp_create(sr, 2, frame_size);
    AVFrame *f = av_frame_alloc();
    f->format = fmt;
    f->sample_rate = sr;
    f->nb_samples = frame_size;
    av_channel_layout_default(&f->ch_layout, 2);
    if (av_frame_get_buffer(f, 0) < 0) abort();

    g_rng = 0x51a7c3d9u;
    float lp = 0.0f;
    float in_l[2048], in_r[2048], out_l[2048], out_r[2048];
    metrics m = {0};
    const int total_samples = sr * 6;

    for (int pos = 0; pos < total_samples; pos += frame_size) {
        for (int i = 0; i < frame_size; ++i) {
            const double t = (double)(pos + i) / (double)sr;
            const float w = next_white();
            lp = 0.85f * lp + 0.15f * w;
            float s = 0.048f * lp; /* room noise floor ~ -42 dBFS */

            /* Isolated loud keyboard hits between sentences: [1.0..2.2) and [4.5..5.7) */
            if ((t >= 1.0 && t < 2.2) || (t >= 4.5 && t < 5.7)) {
                const double t0 = (t < 2.5) ? 1.0 : 4.5;
                const int k = (int)((t - t0) / 0.22);
                const double local = fmod(t - t0, 0.22);
                s += keyboard_click_sample(local, k, w);
            }
            /* Overlapping loud keyboard hits DURING speech: [2.9..3.9) */
            if (include_ov_clicks && t >= 2.9 && t < 3.9) {
                const int k = (int)((t - 2.9) / 0.25);
                const double local = fmod(t - 2.9, 0.25);
                s += keyboard_click_sample(local, k, w);
            }
            if (include_voice)
                s += voice_sample(t);

            in_l[i] = s;
            in_r[i] = s;
        }
        write_stereo(f, frame_size, in_l, in_r);
        gsr_mic_dsp_process(dsp, f, ns_enabled, auto_sens, sens_db);
        read_stereo(f, frame_size, out_l, out_r);

        for (int i = 0; i < frame_size; ++i) {
            const double t = (double)(pos + i) / (double)sr;
            const double vl = out_l[i], vr = out_r[i];
            if (fabs(vl) > m.peak[0]) m.peak[0] = fabs(vl);
            if (fabs(vr) > m.peak[1]) m.peak[1] = fabs(vr);
            if (t >= 0.3 && t < 0.9) {
                m.noise_e[0] += vl * vl; m.noise_e[1] += vr * vr; m.noise_n++;
            } else if (t >= 1.0 && t < 2.2) {
                if (fmod(t - 1.0, 0.22) < 0.030) {
                    m.pre_click_e[0] += vl * vl; m.pre_click_e[1] += vr * vr; m.pre_click_n++;
                }
            } else if (t >= 4.5 && t < 5.7) {
                if (fmod(t - 4.5, 0.22) < 0.030) {
                    m.post_click_e[0] += vl * vl; m.post_click_e[1] += vr * vr; m.post_click_n++;
                }
            } else if (t >= 2.65 && t < 4.0) {
                if (include_ov_clicks && t >= 2.9 && t < 3.9 && fmod(t - 2.9, 0.25) < 0.030) {
                    m.ov_click_e[0] += vl * vl; m.ov_click_e[1] += vr * vr; m.ov_click_n++;
                }
                if (t < 2.88 || t >= 3.95) {
                    m.voice_e[0] += vl * vl; m.voice_e[1] += vr * vr; m.voice_n++;
                }
                const int widx = (int)((t - 2.65) / 0.040);
                if (widx >= 0 && widx < 34) {
                    m.win_e[widx] += vl * vl; m.win_n[widx]++;
                }
            }
        }
    }
    av_frame_free(&f);
    gsr_mic_dsp_destroy(dsp);
    return m;
}

static void check_case(const char *label, enum AVSampleFormat fmt, int sr, int frame_size) {
    metrics off = run_stream(fmt, sr, frame_size, false, false, -60, false, true);
    metrics on_nogate = run_stream(fmt, sr, frame_size, true, false, -60, false, true);
    metrics on_auto = run_stream(fmt, sr, frame_size, true, true, -45, false, true);

    metrics ov_off = run_stream(fmt, sr, frame_size, false, false, -60, true, true);
    metrics ov_on = run_stream(fmt, sr, frame_size, true, false, -60, true, true);
    double ov_click_dry = db_energy(ov_off.ov_click_e[0], ov_off.ov_click_n);
    double ov_click_wet = db_energy(ov_on.ov_click_e[0], ov_on.ov_click_n);
    double ov_voice_only_wet = db_energy(on_nogate.voice_e[0], on_nogate.voice_n);

    double off_n = db_energy(off.noise_e[0], off.noise_n);
    double off_pre = db_energy(off.pre_click_e[0], off.pre_click_n);
    double off_post = db_energy(off.post_click_e[0], off.post_click_n);
    double off_v = db_energy(off.voice_e[0], off.voice_n);

    double on_n = db_energy(on_nogate.noise_e[0], on_nogate.noise_n);
    double on_n_r = db_energy(on_nogate.noise_e[1], on_nogate.noise_n);
    double on_pre = db_energy(on_nogate.pre_click_e[0], on_nogate.pre_click_n);
    double on_post = db_energy(on_nogate.post_click_e[0], on_nogate.post_click_n);
    double on_v = db_energy(on_nogate.voice_e[0], on_nogate.voice_n);
    double on_pk = db_amp(fmax(on_nogate.peak[0], on_nogate.peak[1]));

    double auto_n = db_energy(on_auto.noise_e[0], on_auto.noise_n);
    double auto_pre = db_energy(on_auto.pre_click_e[0], on_auto.pre_click_n);
    double auto_post = db_energy(on_auto.post_click_e[0], on_auto.post_click_n);
    double auto_v = db_energy(on_auto.voice_e[0], on_auto.voice_n);
    double auto_pk = db_amp(fmax(on_auto.peak[0], on_auto.peak[1]));

    double worst_drop = 0.0;
    for (int w = 0; w < 34; ++w) {
        if (off.win_n[w] > 0 && on_nogate.win_n[w] > 0) {
            double d = db_energy(on_nogate.win_e[w], on_nogate.win_n[w]) - db_energy(off.win_e[w], off.win_n[w]);
            if (d < worst_drop) worst_drop = d;
        }
    }

    fprintf(stderr,
        "[DFN3 %s] OFF: noise=%.2f pre=%.2f post=%.2f voice=%.2f ov_click=%.2f | "
        "DFN(no-gate): noise_atten=%.2f(R_diff=%.2f) pre_atten=%.2f post_atten=%.2f ov_click_atten=%.2f(vs_vonly=%.2f) voice_d=%.2f(worst40ms=%.2f) pk=%.2f | "
        "DFN(auto): noise_atten=%.2f pre_atten=%.2f post_atten=%.2f voice_d=%.2f pk=%.2f\n",
        label, off_n, off_pre, off_post, off_v, ov_click_dry,
        off_n - on_n, fabs(on_n - on_n_r), off_pre - on_pre, off_post - on_post,
        ov_click_dry - ov_click_wet, ov_click_wet - ov_voice_only_wet,
        on_v - off_v, worst_drop, on_pk,
        off_n - auto_n, off_pre - auto_pre, off_post - auto_post, auto_v - off_v, auto_pk);

    if (on_pk >= -0.5 || auto_pk >= -0.5) { fprintf(stderr, "FAIL %s: peak saturation\n", label); exit(1); }
    if (fabs(on_n - on_n_r) > 0.5) { fprintf(stderr, "FAIL %s: L/R mismatch\n", label); exit(1); }
    if (off_n - on_n < 12.0) { fprintf(stderr, "FAIL %s: noise atten %.2f < 12 dB\n", label, off_n - on_n); exit(1); }
    if (off_pre - on_pre < 15.0 || off_post - on_post < 15.0) { fprintf(stderr, "FAIL %s: isolated click atten < 15 dB\n", label); exit(1); }
    if (fabs(on_v - off_v) > 3.5) { fprintf(stderr, "FAIL %s: voice delta %.2f\n", label, on_v - off_v); exit(1); }
}

static void check_gate_and_lazy_and_cpu(void) {
    const int sr = 48000, n = 480;
    float in_l[480], in_r[480], out_l[480], out_r[480];
    AVFrame *f = av_frame_alloc();
    f->format = AV_SAMPLE_FMT_FLTP;
    f->sample_rate = sr;
    f->nb_samples = n;
    av_channel_layout_default(&f->ch_layout, 2);
    if (av_frame_get_buffer(f, 0) < 0) abort();

    gsr_mic_dsp *dsp = gsr_mic_dsp_create(sr, 2, n);
    for (int i = 0; i < n; ++i) {
        in_l[i] = 0.05f * sinf(2.0f * 3.14159265f * 260.0f * (float)i / (float)sr);
        in_r[i] = in_l[i];
    }
    double t0 = now_ms();
    for (int k = 0; k < 500; ++k) {
        write_stereo(f, n, in_l, in_r);
        gsr_mic_dsp_process(dsp, f, false, false, -60);
    }
    double off_ms_per_frame = (now_ms() - t0) / 500.0;
    fprintf(stderr, "[LAZY OFF] %.5f ms / 10ms frame (%.3f%% of 1 core)\n", off_ms_per_frame, off_ms_per_frame * 10.0);

    write_stereo(f, n, in_l, in_r);
    double init_t0 = now_ms();
    gsr_mic_dsp_process(dsp, f, true, false, -60);
    double init_ms = now_ms() - init_t0;
    for (int k = 0; k < 20; ++k) {
        write_stereo(f, n, in_l, in_r);
        gsr_mic_dsp_process(dsp, f, true, false, -60);
    }
    t0 = now_ms();
    for (int k = 0; k < 500; ++k) {
        write_stereo(f, n, in_l, in_r);
        gsr_mic_dsp_process(dsp, f, true, false, -60);
    }
    double dfn_ms_per_frame = (now_ms() - t0) / 500.0;
    fprintf(stderr, "[CPU DFN3_ll] init=%.1f ms | steady=%.3f ms / 10ms frame (%.2f%% of 1 core)\n",
        init_ms, dfn_ms_per_frame, dfn_ms_per_frame * 10.0);

    write_stereo(f, n, in_l, in_r);
    gsr_mic_dsp_process(dsp, f, false, false, -60);
    gsr_mic_dsp_destroy(dsp);

    dsp = gsr_mic_dsp_create(sr, 2, n);
    double dry_lo = 0.0, wet_lo = 0.0, dry_hi = 0.0, wet_hi = 0.0;
    int clo = 0, chi = 0;
    for (int pos = 0; pos < sr * 3; pos += n) {
        for (int i = 0; i < n; ++i) {
            const double t = (double)(pos + i) / (double)sr;
            float amp = (t >= 1.5 && t < 2.6) ? 0.158f : 0.0316f;
            float s = amp * sinf(2.0f * 3.14159265f * 300.0f * (float)t);
            in_l[i] = s; in_r[i] = s;
        }
        write_stereo(f, n, in_l, in_r);
        gsr_mic_dsp_process(dsp, f, false, false, -24);
        read_stereo(f, n, out_l, out_r);
        for (int i = 0; i < n; ++i) {
            const double t = (double)(pos + i) / (double)sr;
            if (t >= 0.6 && t < 1.4) { dry_lo += in_l[i]*in_l[i]; wet_lo += out_l[i]*out_l[i]; clo++; }
            else if (t >= 1.7 && t < 2.5) { dry_hi += in_l[i]*in_l[i]; wet_hi += out_l[i]*out_l[i]; chi++; }
        }
    }
    gsr_mic_dsp_destroy(dsp);
    av_frame_free(&f);
    double lo_atten = db_energy(dry_lo, clo) - db_energy(wet_lo, clo);
    double hi_delta = db_energy(wet_hi, chi) - db_energy(dry_hi, chi);
    fprintf(stderr, "[MANUAL -24dB] below(-30dB)_atten=%.2f dB above(-16dB)_delta=%.2f dB\n", lo_atten, hi_delta);
    if (lo_atten < 20.0) { fprintf(stderr, "FAIL manual -24 below atten %.2f < 20 dB\n", lo_atten); exit(1); }
    if (fabs(hi_delta) > 2.0) { fprintf(stderr, "FAIL manual -24 above delta %.2f\n", hi_delta); exit(1); }
}

int main(void) {
    check_case("S16/48k/960", AV_SAMPLE_FMT_S16, 48000, 960);
    check_case("FLTP/48k/1024", AV_SAMPLE_FMT_FLTP, 48000, 1024);
    check_case("S16/44.1k/960", AV_SAMPLE_FMT_S16, 44100, 960);
    check_gate_and_lazy_and_cpu();
    return 0;
}
"""
        self._run_dfn_fixture(source)
