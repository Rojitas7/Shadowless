"""Route integrity at the recorder's save validation boundary, with a fake graph."""
from pathlib import Path
import json
import subprocess
import tempfile
import unittest

from test_dynamic_audio import ENGINE, compile_fixture


@unittest.skipUnless(ENGINE and ENGINE.is_dir(), "set SHADOWLESS_GSR_SRC")
class Rc9RouteTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.directory = directory.name
        source = Path(__file__).with_name("rc9_route_fixture.c").read_text()
        cls.executable = compile_fixture(
            cls.directory, source.replace("ENGINE_SOURCE/", f"{ENGINE}/"),
            ["libpipewire-0.3", "libavformat", "libavcodec", "libavutil", "libavfilter",
             "libdrm", "x11", "xrandr"],
            ["src/log.c", "src/json.c", "src/utils.c"],
        )

    def run_case(self, name):
        result = subprocess.run([self.executable, name], cwd=self.directory,
                                capture_output=True, text=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stderr

    def test_excluded_overflow_is_never_linked_or_reported_as_mixed(self):
        self.assert_overflow_logs("excluded-overflow", expected_mixed=[])

    def test_live_overflow_exclusion_unlinks_and_reinclusion_relinks(self):
        self.assert_overflow_logs("live-excluded-overflow", expected_mixed=['Music "work"\n'])

    def assert_overflow_logs(self, case, expected_mixed):
        logs = self.run_case(case).splitlines()
        for tag, expected in (("shadowless-excluded-overflow", ['Music "work"\n']),
                              ("shadowless-audio-overflow", expected_mixed)):
            prefix = f"gsr info: {tag}: "
            self.assertEqual([json.loads(line.removeprefix(prefix))["name"]
                              for line in logs if line.startswith(prefix)], expected)

    def test_queued_loss_blocks_both_saves(self):
        for save in ("replay", "recording"):
            with self.subTest(save=save):
                self.run_case("queued-" + save)

    def test_loss_delivered_after_window_end_blocks_both_saves(self):
        for save in ("replay", "recording"):
            with self.subTest(save=save):
                self.run_case("late-" + save)

    def test_stalled_fence_blocks_both_saves(self):
        for save in ("replay", "recording"):
            with self.subTest(save=save):
                self.run_case("stall-" + save)

    def test_departure_during_confirmation_allows_both_saves(self):
        for save in ("replay", "recording"):
            with self.subTest(save=save):
                self.run_case("departure-" + save)

    def test_overlapping_fence_waiters_match_their_own_replies(self):
        for timeout in (0, 1, 2):
            with self.subTest(timeout_waiter=timeout):
                self.run_case(f"overlap-{timeout}")

    def test_partial_coverage_survives_confirmation_until_replacement(self):
        self.run_case("port")

    def test_replacement_on_wrong_side_cannot_reset_coverage(self):
        self.run_case("wrong-side")

    def test_confirmed_mono_layout_recovers(self):
        for case in ("layout", "declared-layout", "declared-after-mono"):
            with self.subTest(case=case):
                self.run_case(case)

    def test_clean_mono_and_state_update_preserve_coverage(self):
        self.run_case("mono")

    def test_live_rename_and_classification_transfer_track_the_gap(self):
        for case in ("rename", "reclassify"):
            with self.subTest(case=case):
                self.run_case(case)

    def test_virtual_source_keeps_only_outage_before_transition(self):
        for case in ("virtual-healthy", "virtual-outage", "virtual-waiting-stem"):
            with self.subTest(case=case):
                self.run_case(case)

    def test_declared_stereo_needs_both_sides_at_startup(self):
        self.run_case("partial-stereo")

    def test_unspecified_layout_can_start_with_one_channel(self):
        self.run_case("partial-unspecified")

    def test_first_ready_then_loss_before_any_healthy_fence(self):
        for case in ("first-batch", "first-batch-early-fence"):
            with self.subTest(case=case):
                self.run_case(case)

    def test_background_checkpoint_requires_an_advancing_healthy_route(self):
        self.run_case("checkpoint")

    def test_first_full_readiness_before_deadline(self):
        self.run_case("startup")

    def test_partial_retry_stays_in_setup_grace(self):
        self.run_case("retry")

    def test_timeout_and_loss_after_full_readiness(self):
        for case in ("timeout", "after-ready"):
            with self.subTest(case=case):
                self.run_case(case)

    def test_recording_ignores_only_pause_confined_outages(self):
        for case in ("paused", "cross-resume", "stop-paused", "between-pauses"):
            with self.subTest(case=case):
                self.run_case(case)
