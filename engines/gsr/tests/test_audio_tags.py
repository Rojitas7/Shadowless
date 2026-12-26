"""Every `shadowless-audio-*` log tag the patched engine emits must be understood by the adapter.

The adapter (crates/gsr-adapter/src/process.rs) treats an unknown `gsr info: shadowless-audio-` line as
InvalidRecorderAudioEvent, which marks the replay incomplete and refuses every save. A new engine diagnostic in
that namespace therefore breaks saving; diagnostics belong under another tag. Found with patch 0415 (lab scenario 11).
"""
import os
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
# Parsed by crates/gsr-adapter/src/wire.rs `audio_event` or matched literally in process.rs.
KNOWN_TO_ADAPTER = {"app", "app-failed", "overflow", "finalized", "finalize-failed", "mic", "finalizing", "ready",
                    "default-output-changed"}
# Deliberately fail-closed: the adapter must refuse saves after these (router loss, identity bookkeeping exhausted).
FAIL_CLOSED = {"overflow-limit", "router-failed"}


class AudioTagTest(unittest.TestCase):
    def test_engine_audio_tags_are_known_to_the_adapter(self):
        src = os.environ.get("SHADOWLESS_GSR_SRC")
        if not src:
            self.skipTest("SHADOWLESS_GSR_SRC is not set")
        tags = set()
        for path in Path(src).rglob("*.[ch]"):
            text = path.read_text(errors="replace")
            for literal in re.findall(r'"([^"\n]*shadowless-audio-[^"\n]*)"', text):
                if "shadowless-engine-contract:" in literal:
                    continue  # contract lines are parsed separately; unknown contract kinds are ignored
                self.assertNotIn("shadowless-audio-%", literal, f"{path.name}: a computed tag cannot be checked")
                tags.update(re.findall(r"shadowless-audio-([a-z][a-z-]*[a-z])(?=[:%\s]|$)", literal))
        self.assertTrue(tags, "no shadowless-audio tags found; wrong source tree?")
        unknown = tags - KNOWN_TO_ADAPTER - FAIL_CLOSED
        self.assertFalse(unknown, f"engine emits shadowless-audio tags the adapter would reject: {sorted(unknown)}")

    def test_remainder_track_is_never_gated_as_an_excluded_app(self):
        # 0414 encodes silence for a dynamic track whose `included` flag is false. The remainder ("PC (other)") is a
        # dynamic track without an application choice: it must start included (patch 0416), or it is always silent.
        src = os.environ.get("SHADOWLESS_GSR_SRC")
        if not src:
            self.skipTest("SHADOWLESS_GSR_SRC is not set")
        recorder = (Path(src) / "src/recorder/recorder.c").read_text()
        setup = recorder[recorder.index("static int recorder_setup_audio(gsr_recorder *self)"):]
        setup = setup[:setup.index("\n}\n")]
        self.assertIn("dynamic_source = merged.route == GSR_DYNAMIC_AUDIO_ROUTE_REMAINDER", setup)
        self.assertIn("atomic_init(&audio_track.included, true);", setup)

    def test_known_tags_match_the_adapter_parser(self):
        wire = (ROOT / "crates/gsr-adapter/src/wire.rs").read_text()
        parsed = set(re.findall(r'^\s*"([a-z-]+)" => [A-Z]', wire, re.M))
        self.assertTrue({"app", "app-failed", "overflow", "finalized", "finalize-failed", "mic"} <= parsed, parsed)


if __name__ == "__main__":
    unittest.main()
