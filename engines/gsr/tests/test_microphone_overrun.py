"""Model PipeWire's record-ring recovery and exercise the engine's timed reader."""
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import unittest


ENGINE = Path(os.environ["SHADOWLESS_GSR_SRC"]) if os.environ.get("SHADOWLESS_GSR_SRC") else None


def record_pcm(fragsize, maxlength, muted, delayed_dispatch, quantum_frames=416):
    # Stereo S32 at 48 kHz. Delay the first send until five quanta have arrived.
    # The last quantum aligns the input to a whole fragment without losses.
    frame_bytes = 8
    pending, received, skipped = [], [], []
    fragment_frames = fragsize // frame_bytes
    burst_frames = 5 * quantum_frames
    tail_frames = -burst_frames % fragment_frames
    total_frames = burst_frames + tail_frames
    source = [0] * total_frames if muted else list(range(1, total_frames + 1))
    offset = 0
    for tick, frames in enumerate([quantum_frames] * 5 + [tail_frames]):
        pending.extend(source[offset:offset + frames])
        offset += frames
        if delayed_dispatch and tick < 4:
            continue
        # PipeWire 1.6.12 pulse-server.c: do_process_done checks the ring
        # before sending complete fragments and catches up to the newest one.
        available = len(pending) * frame_bytes
        if available > maxlength:
            skipped.append(available - fragsize)
            del pending[:-fragment_frames]
        send_frames = len(pending) // fragment_frames * fragment_frames
        received.extend(pending[:send_frames])
        del pending[:send_frames]
    return source, received, pending, skipped


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class MicrophoneOverrunTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.fixture = Path(directory.name) / "microphone"
        flags = shlex.split(subprocess.check_output(
            ["pkg-config", "--cflags", "--libs", "libpulse"], text=True))
        subprocess.run(
            ["cc", "-Wall", "-Wextra", "-Werror", "-ffunction-sections", "-fdata-sections",
             "-Wl,--gc-sections", "-I", str(ENGINE / "src"),
             str(Path(__file__).with_name("microphone_read_fixture.c")),
             str(ENGINE / "src/log.c"), str(ENGINE / "src/json.c"),
             *flags, "-lm", "-o", str(cls.fixture)],
            check=True, timeout=20)

    def test_pipewire_recovery_discards_samples_even_when_muted(self):
        for muted in (False, True):
            with self.subTest(muted=muted):
                source, received, pending, skipped = record_pcm(3840, 15360, muted, True)
                self.assertEqual(skipped, [12800])
                self.assertEqual(len(pending), 320)
                self.assertEqual(received + pending, source[1600:])
                self.assertEqual(record_pcm(3840, 15360, muted, False), (source, source, [], []))

    def test_requested_headroom_preserves_pcm_through_the_observed_burst(self):
        output = subprocess.check_output([self.fixture, "attributes"], text=True, timeout=5)
        maxlength, fragsize = map(int, output.split())
        self.assertEqual(fragsize, 3840)
        # PipeWire's four-fragment floor explains the effective journal limit
        # even though the old client requested only one fragment.
        effective_maxlength = max(maxlength, 4 * fragsize)
        for quantum_frames in (416, 512):
            for muted in (False, True):
                with self.subTest(quantum_frames=quantum_frames, muted=muted):
                    source, received, pending, skipped = record_pcm(
                        fragsize, effective_maxlength, muted, True, quantum_frames)
                    self.assertEqual(skipped, [])
                    self.assertEqual(pending, [])
                    self.assertEqual(received, source)
        self.assertLessEqual(maxlength, 8 * fragsize)

    def test_reader_wakes_for_partial_pcm_and_bounds_idle_wait(self):
        result = subprocess.run([self.fixture], capture_output=True, text=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)
