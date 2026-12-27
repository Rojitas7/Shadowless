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
    gsr_mic_dsp_config dsp = {2, false, -30};

    write_levels(argv[1], "0.5 2\n");
    assert(gsr_audio_gain_read_with_dsp(argv[1], &gains, &dsp));
    assert(gains.system == 0.5 && gains.microphone == 2.0);
    assert(dsp.ns_mode == 0 && dsp.auto_sens && dsp.sens_db == -45);

    write_levels(argv[1], "0.4 1.5 0.3 0.2\nmic_dsp 2 0 -38\n");
    assert(gsr_audio_gain_read_with_dsp(argv[1], &gains, &dsp));
    assert(gains.system == 0.4 && gains.microphone == 1.5 && gains.game == 0.3 && gains.music == 0.2);
    assert(dsp.ns_mode == 2 && !dsp.auto_sens && dsp.sens_db == -38);

    const char *bad[] = {
        "1 1\n\n",
        "1 1\nother 1 0 -40\n",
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
        assert(dsp.ns_mode == 2 && !dsp.auto_sens && dsp.sens_db == -38);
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
