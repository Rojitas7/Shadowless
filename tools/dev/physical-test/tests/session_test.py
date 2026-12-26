"""Run only the fake AppImage, private Unix sockets and lavfi media."""
from contextlib import contextmanager
from datetime import datetime, timezone
import errno
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import time
import unittest
from urllib.parse import unquote


HERE = Path(__file__).resolve().parent
SESSION = HERE.parent / "session.sh"


class SessionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        workspace = tempfile.TemporaryDirectory(prefix="sl-session-media-")
        cls.addClassCleanup(workspace.cleanup)
        with socket.socket(socket.AF_UNIX) as probe:
            try:
                probe.bind(str(Path(workspace.name) / "probe.sock"))
                cls.transport = "unix"
            except PermissionError as error:
                if error.errno not in (errno.EPERM, errno.EACCES):
                    raise
                cls.transport = "files"
        print(f"Fixture transport: {cls.transport}", flush=True)
        cls.good = Path(workspace.name) / "good.mp4"
        cls.silent = Path(workspace.name) / "silent.mp4"
        cls.corrupt = Path(workspace.name) / "corrupt.mp4"
        cls.mkv = Path(workspace.name) / "good.mkv"
        cls.make_clip(cls.good, 3)
        cls.make_clip(cls.silent, 1)
        cls.make_clip(cls.mkv, 3)
        packets = json.loads(subprocess.check_output(
            ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_packets",
             "-show_entries", "packet=pos,size", "-of", "json", cls.good], text=True))["packets"]
        data = bytearray(cls.good.read_bytes())
        # Destroy compressed frames but keep the MP4 tables and audio intact.
        for packet in packets[8:15]:
            start, size = int(packet["pos"]), int(packet["size"])
            data[start + 8:start + size] = bytes(size - 8)
        cls.corrupt.write_bytes(data)
        decoded = subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-i", cls.corrupt,
                                  "-f", "null", "-"], capture_output=True, text=True)
        if not decoded.stderr:
            raise AssertionError("Corrupt fixture produced no decoder error")

    @staticmethod
    def make_clip(output, audio):
        command = ["ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i", "testsrc2=s=64x64:r=30:d=1"]
        for frequency in (440, 550, 660)[:audio]:
            command.extend(["-f", "lavfi", "-i", f"sine=frequency={frequency}:duration=1"])
        command.extend(["-map", "0:v", "-c:v", "mpeg4", "-c:a", "aac"])
        for i, title in enumerate(("PC (other)", "Microphone", "App: Firefox")[:audio]):
            command.extend(["-map", f"{i + 1}:a", f"-metadata:s:a:{i}", f"handler_name={title}",
                            f"-metadata:s:a:{i}", f"title={title}"])
        subprocess.run(command + [output], check=True, timeout=20)

    def setUp(self):
        workspace = tempfile.TemporaryDirectory(prefix="sl-session-")
        self.addCleanup(workspace.cleanup)
        self.base = Path(workspace.name)
        self.runtime = self.base / "runtime"
        self.runtime.mkdir(mode=0o700)
        self.bin = self.base / "bin"
        self.bin.mkdir()
        self.session = self.base / SESSION.name
        shutil.copy2(SESSION, self.session)
        if self.transport == "files":
            code = self.session.read_text()
            adapter = "from socket_double import FixtureSocket\nsocket.socket = FixtureSocket"
            code = code.replace("try:\n    os.umask(0o077)", adapter + "\n\ntry:\n    os.umask(0o077)")
            self.session.write_text(code)
        self.owner_home = self.base / "owner-home"
        self.owner_home.mkdir()
        self.env = dict(os.environ, HOME=str(self.owner_home), XDG_RUNTIME_DIR=str(self.runtime), WAYLAND_DISPLAY="wayland-fixture",
                        DBUS_SESSION_BUS_ADDRESS="unix:path=/tmp/fake-session-bus",
                        PATH=f"{self.bin}:{os.environ['PATH']}", FIXTURE_SCRIPT=str(HERE / "fake_core.py"),
                        APPIMAGE_EXTRACT_AND_RUN="1", FIXTURE_TRANSPORT=self.transport,
                        PYTHONPATH=str(HERE), PYTHONDONTWRITEBYTECODE="1")
        self.run_dir = self.base / "runs/current"
        self.evidence = self.run_dir / "evidence"
        self.clips = self.run_dir / "home/Videos/Shadowless"
        self.logs = self.run_dir / "state/Shadowless/logs"
        self.core_socket = self.runtime / "Shadowless/core.sock"
        # The fixture runtime has no systemd user manager: run the scoped command directly, and report no scope.
        for name, body in (("systemd-run", 'while [ "$1" != "--" ]; do shift; done; shift; exec "$@"'),
                           ("systemctl", "exit 0")):
            (self.bin / name).write_text(f"#!/usr/bin/env bash\n{body}\n")
            (self.bin / name).chmod(0o755)
        wire = self.bin / "pw-dump"
        wire.write_text(
            """#!/usr/bin/env python3
import json
import os
from pathlib import Path
graph = []
path = Path(os.environ["HOME"]).parent / "fixture-state.json"
if path.exists() and json.loads(path.read_text())["app"]:
    graph = [
        {"id": 7, "type": "PipeWire:Interface:Node", "info": {"props": {
            "application.name": "Firefox", "media.class": "Stream/Output/Audio"}}},
        {"id": 8, "type": "PipeWire:Interface:Node", "info": {"props": {
            "application.process.binary": "gpu-screen-recorder", "media.class": "Stream/Input/Audio"}}},
        {"id": 9, "type": "PipeWire:Interface:Link", "info": {
            "output-node-id": 7, "input-node-id": 8, "state": "active"}},
    ]
print(json.dumps(graph))
""")
        wire.chmod(0o700)
        self.addCleanup(self.stop_if_needed)

    def cmd(self, *args, code=0, timeout=45):
        result = subprocess.run([self.session, *args], cwd=self.base, env=self.env,
                                capture_output=True, text=True, timeout=timeout)
        self.assertEqual(result.returncode, code, f"{args}: {result.stdout}\n{result.stderr}")
        return result

    def stop_if_needed(self):
        if (self.evidence / "baseline.processes.json").exists() and not (self.evidence / "cleanup.json").exists():
            subprocess.run([self.session, "stop"], env=self.env, cwd=self.base,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=45, check=False)

    def prepare(self, *args):
        return self.cmd("prepare", HERE / "fake-appimage.sh", "--synthetic", *args)

    def update(self, **fields):
        file = self.run_dir / "fixture-state.json"
        state = json.loads(file.read_text())
        file.write_text(json.dumps(dict(state, **fields)))

    def mark(self, *args):
        self.cmd("mark", *args)

    def read_report(self, code):
        self.cmd("verify", code=code)
        return (self.run_dir / "REPORT.md").read_text()

    def outcome(self, text, row, expected):
        self.assertIn(f"| {row} | {expected} |", text)

    @contextmanager
    def listener(self, endpoint):
        if self.transport == "files":
            endpoint.write_text(str(os.getpid()))
            try:
                yield
            finally:
                endpoint.unlink()
        else:
            with socket.socket(socket.AF_UNIX) as server:
                server.bind(str(endpoint))
                server.listen(8)
                try:
                    yield
                finally:
                    endpoint.unlink()

    def test_finish_archive(self):
        self.prepare()
        self.cmd("start")
        archive = self.owner_home / ".local/share/dev-artifacts/shadowless/physical-acceptance"
        self.assertIn("running", self.cmd("finish-archive", "keep", code=1).stderr)
        self.assertFalse((archive / "keep").exists())
        self.cmd("stop")
        self.assertIn("outside", self.cmd("finish-archive", self.base / "outside", code=1).stderr)
        actual_run = self.run_dir.resolve()
        tagged = subprocess.Popen(["sleep", "30"], env=dict(self.env, SHADOWLESS_PHYSICAL_RUN=str(actual_run)))
        try:
            self.assertIn("running", self.cmd("finish-archive", "keep", code=1).stderr)
        finally:
            tagged.terminate()
            tagged.wait()
        outside = self.base / "outside"
        outside.mkdir()
        (self.evidence / "clip-roots.jsonl").write_text(json.dumps(str(outside)) + "\n")
        self.assertIn("outside", self.cmd("finish-archive", "keep", code=1).stderr)
        (self.evidence / "clip-roots.jsonl").unlink()
        self.assertTrue(actual_run.is_dir())
        private = self.clips.parent.parent.resolve()
        self.clips.mkdir(parents=True, exist_ok=True)
        clip = self.clips / "a clip.mkv"
        clip.write_bytes(b"clip")
        (self.run_dir / "RESULTS.txt").write_text("Manual results\n")
        (self.evidence / "marks.jsonl").write_text('{"label": "example"}\n')
        (self.evidence / "manual-export.mkv").write_bytes(b"manual clip")
        self.cmd("finish-archive", "keep")
        self.assertFalse(self.run_dir.is_symlink())
        self.assertFalse(private.exists())
        saved = archive / "keep"
        self.assertEqual((saved / "RESULTS.txt").read_text(), "Manual results\n")
        self.assertTrue((saved / "evidence/marks.jsonl").is_file())
        self.assertIn("a clip.mkv", (saved / "clip-manifest.json").read_text())
        self.assertFalse(list(saved.rglob("*.mkv")))
        self.prepare()
        self.clips.mkdir(parents=True, exist_ok=True)
        clip.write_bytes(b"clip")
        self.cmd("finish-archive", "with-clips", "--with-clips")
        self.assertEqual([path.read_bytes() for path in (archive / "with-clips").rglob("*.mkv")], [b"clip"])

    def test_listening_production_and_legacy_sockets_block_prepare(self):
        self.core_socket.parent.mkdir()
        for endpoint in (self.core_socket, self.runtime / "shadowless-linux.sock",
                         self.runtime / "captail-linux.sock"):
            with self.subTest(endpoint=endpoint), self.listener(endpoint):
                result = self.cmd("prepare", HERE / "fake-appimage.sh", "--synthetic", code=1)
                self.assertIn("Quit the running Shadowless", result.stderr)
                self.assertFalse(self.run_dir.exists())

    def test_foreign_socket_cannot_receive_stop(self):
        self.prepare()
        self.core_socket.parent.mkdir()
        with self.listener(self.core_socket):
            result = self.cmd("start", code=1)
            self.assertIn("Quit the running Shadowless", result.stderr)
            result = self.cmd("req", "quit", code=1)
            self.assertIn("another instance", result.stderr)
            self.cmd("stop")
            self.assertTrue(self.core_socket.exists())
            self.assertFalse((self.run_dir / "logs/quit.log").exists())

    def test_legacy_config_is_copied_and_output_stays_in_run(self):
        legacy = self.base / "old.conf"
        outside = self.base / "personal videos"
        outside.mkdir()
        settings = f'[General]\nmic=true\noutputDirectory="{outside}"\n[startup]\nstartReplayOnLaunch=true\n'
        legacy.write_text(settings)
        self.prepare("--legacy-config", legacy)
        self.assertEqual((self.run_dir / "config/Shadowless/Shadowless.conf").read_text(), settings)
        self.assertEqual(legacy.read_text(), settings)
        seeded = (self.run_dir / "config/Shadowless/core-settings").read_text().strip()
        self.assertEqual(unquote(seeded), f"output_root={self.clips.resolve()} replay_on_launch=off")
        self.assertEqual(list(outside.iterdir()), [])

    def test_release_sheet_mark_and_verify_after_tray_quit(self):
        self.prepare("--acceptance-040")
        self.cmd("start")
        self.mark("discord", "WEBRTC VoiceEngine")
        shutil.copyfile(self.silent, self.clips / "single track.mp4")
        self.mark("mode-single")
        self.mark("player")
        for name in ("kept tracks.mp4", "merged tracks.mp4"):
            shutil.copyfile(self.silent, self.clips / name)
        self.mark("editor")
        self.cmd("req", "quit")
        self.cmd("stop")
        report = self.read_report(0)
        self.outcome(report, "Quick Editor export", "PASS")
        self.outcome(report, "Cleanup processes, sockets and AppImage mount", "PASS")
        self.assertIn("WEBRTC VoiceEngine", (self.evidence / "marks.jsonl").read_text())
        self.assertTrue((self.evidence / "mark-001/pipewire.json").is_file())
        self.assertTrue((self.evidence / "mark-001/core.log").is_file())

    def test_clean_session_and_failures_supported_by_evidence(self):
        self.prepare()
        desktop_shell = self.base / "qs"
        shutil.copy2(shutil.which("sleep"), desktop_shell)
        shell = subprocess.Popen([desktop_shell, "45"])
        self.addCleanup(shell.wait)
        self.addCleanup(shell.terminate)
        self.cmd("start")
        env = json.loads((self.run_dir / "state/fixture-env.json").read_text())
        for key, directory in (("HOME", "home"), ("XDG_CONFIG_HOME", "config"),
                               ("XDG_STATE_HOME", "state"), ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data")):
            self.assertEqual(env[key], str(self.run_dir.resolve() / directory))
        for key in ("XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
            self.assertEqual(env[key], self.env[key])
        self.assertIn("capture-state", self.cmd("req", "capture-state").stdout)
        self.mark("replay-on")
        self.update(muted=True)
        self.mark("mic-mute")
        time.sleep(0.025)
        interval = time.time()
        self.update(muted=False)
        self.mark("mic-unmute")
        self.update(app=True)
        self.mark("app-join", "Firefox")
        for i, media in enumerate((self.good, self.mkv, self.good), 1):
            shutil.copyfile(media, self.clips / f"replay-{i}{media.suffix}")
            self.mark(f"save-{i}")
        self.update(app=False)
        self.mark("app-leave", "Firefox")
        self.update(interactive=True)
        self.mark("altz-open")
        self.update(interactive=False)
        self.mark("altz-close")
        self.mark("player")
        shutil.copyfile(self.good, self.clips / "editor export.mp4")
        self.mark("editor-export")
        self.cmd("stop")
        self.assertFalse(self.core_socket.exists())
        self.assertTrue((self.run_dir / "sampler-done").exists())
        samples = [json.loads(line) for line in (self.evidence / "samples.jsonl").read_text().splitlines()]
        self.assertTrue(any(sample["status"].get("replay_active") for sample in samples))
        self.assertTrue(any(proc["rss_kib"] > 0 for sample in samples for proc in sample["processes"]))
        marks = [json.loads(line) for line in (self.evidence / "marks.jsonl").read_text().splitlines()]
        self.assertEqual(len(marks), 12)

        def overrun(stamp):
            return datetime.fromtimestamp(stamp, timezone.utc).isoformat(timespec="milliseconds").replace(
                "+00:00", "Z") + ' engine-diagnostic "[Shadowless microphone] overrun recover read:48 avail:16 max:8"\n'

        with (self.logs / "core.log").open("a") as log:
            log.write(overrun(interval - 10) + overrun(interval + 10))
        report = self.read_report(0)
        self.assertIn("SYNTHETIC (fixture run)", report)
        for row in ("Cleanup processes, sockets and AppImage mount", "Cleanup PipeWire", "P2 Desktop shell PID", "P1 Muted overruns",
                    "P1 Microphone after unmute", "P3 App joined and left", "P3 App track in replay",
                    "P4 Replay incomplete rejection", "P5 Core overlay feed and Alt+Z", "P6 Quick Editor export"):
            self.outcome(report, row, "PASS")

        with (self.logs / "core.log").open("a") as log:
            log.write(overrun(interval))
            log.write('capture-command command="save" error="Replay audio is incomplete. '
                      'Restart replay to start a new buffer."\n')
        report = self.read_report(1)
        self.outcome(report, "P1 Muted overruns", "FAIL")
        self.outcome(report, "P4 Replay incomplete rejection", "FAIL")
        self.assertIn("1 timestamped overrun line(s)", report)

        shutil.copyfile(self.corrupt, self.clips / "replay-1.mp4")
        shutil.copyfile(self.silent, self.clips / "replay-3.mp4")
        report = self.read_report(1)
        self.outcome(report, "replay-1.mp4", "FAIL")
        self.assertIn("full decode reported errors", next(line for line in report.splitlines()
                                                         if line.startswith("| replay-1.mp4 ")))
        self.outcome(report, "replay-3.mp4", "FAIL")
        self.assertIn("expected separate system and microphone audio tracks", report)
        self.outcome(report, "P1 Microphone after unmute", "FAIL")

    def test_leftover_process_fails_even_after_safe_escalation(self):
        self.prepare()
        self.cmd("start")
        (self.run_dir / "leave-overlay").touch()
        other = self.base / "shadowless-overlay"
        shutil.copy2(Path(shutil.which("python3")).resolve(), other)
        env = dict(self.env, SHADOWLESS_PHYSICAL_RUN=str(self.run_dir.resolve()))
        with subprocess.Popen([other, "-c", "import time; time.sleep(60)"], env=env) as unrelated:
            try:
                self.cmd("stop")
                self.assertIsNone(unrelated.poll())
            finally:
                unrelated.terminate()
        report = self.read_report(1)
        self.outcome(report, "Cleanup processes, sockets and AppImage mount", "FAIL")
        evidence = json.loads((self.evidence / "cleanup.json").read_text())
        self.assertEqual(len(evidence["graceful"]["processes"]), 1)
        self.assertEqual(Path(evidence["graceful"]["processes"][0]["exe"]).name, "shadowless-overlay")
        self.assertEqual(evidence["remaining"]["processes"], [])
        self.assertTrue(evidence["escalations"])


if __name__ == "__main__":
    unittest.main()
