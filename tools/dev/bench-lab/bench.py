"""One benchmark run inside the isolated E2E lab (see README.md). Reuses e2e-capture's Session for the private
sway, PipeWire, portal and D-Bus; drives either the unified Core or the 0.3 legacy app with equivalent settings;
samples /proc at 1 Hz and writes /out/bench.json. Analysis of the saved clips happens on the host (analyze.py)."""
import json
import os
from pathlib import Path
import re
import signal
import socket
import subprocess
import sys
import threading
import time

sys.path.insert(0, "/harness")
from media import run  # noqa: E402
from session import CORE, APP, OUT, RUNTIME, SOCKET, WORK, Session, processes, wait_for  # noqa: E402

CONFIG = json.loads(os.environ["E2E_BENCH"])
SUBJECT = CONFIG["subject"]            # unified | unified-app | legacy
FPS, KBPS, REPLAY = CONFIG.get("fps", 60), CONFIG.get("kbps", 8000), CONFIG.get("replay", 30)
LEGACY_APP = "/legacy/app/shadowless"
ROLES = {CORE: "core", APP: "app", "/bundle/engine/gpu-screen-recorder": "engine",
         LEGACY_APP: "app", "/legacy-engine/gpu-screen-recorder.bin": "engine"}
TICK = os.sysconf("SC_CLK_TCK")


def proc_sample(pid):
    base = Path(f"/proc/{pid}")
    stat = (base / "stat").read_text().rsplit(")", 1)[1].split()
    status = (base / "status").read_text()
    rollup = (base / "smaps_rollup").read_text()
    io = dict(line.split(": ") for line in (base / "io").read_text().splitlines())
    field = lambda text, key: int(re.search(rf"^{key}:\s+(\d+)", text, re.M)[1])
    return {"cpu_s": (int(stat[11]) + int(stat[12])) / TICK, "rss_kib": field(rollup, "Rss"), "pss_kib": field(rollup, "Pss"),
            "vol_ctx": field(status, "voluntary_ctxt_switches"), "invol_ctx": field(status, "nonvoluntary_ctxt_switches"),
            "threads": field(status, "Threads"), "read_bytes": int(io["read_bytes"]), "write_bytes": int(io["write_bytes"])}


class Bench(Session):
    def __init__(self):
        super().__init__(1)
        self.out = {"subject": SUBJECT, "config": CONFIG, "samples": [], "saves": [], "mpv": [], "errors": []}
        self.clips = self.core_media                 # Session.published() accepts only clips under it
        self.stop_sampling = threading.Event()

    # ---- workload -------------------------------------------------------------------------------------------
    def start_marker(self):
        # 60 fps source: the box moves every frame, so a repeated encoded frame is a real stall. Flash + 2.4 kHz
        # beep every 2 s (sync.py); a continuous 440 Hz tone underneath for audio continuity.
        run("ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i", f"color=black:s=640x360:r={FPS}:d=125",
            "-f", "lavfi", "-i",
            "aevalsrc='0.14*sin(2*PI*440*t)+0.32*sin(2*PI*2400*t)*lt(mod(t,2),0.20)':s=48000:d=125",
            "-f", "lavfi", "-i", f"testsrc2=s=96x54:r={FPS}:d=125",
            "-filter_complex", "[0:v][2:v]overlay=x='mod(n*4,544)':y=16,"
            "drawbox=c=white:t=fill:enable='lt(mod(t,2),0.20)'[video]",
            "-map", "[video]", "-map", "1:a", "-c:v", "libx264", "-preset", "ultrafast", "-threads", "2",
            "-ac", "2", "-c:a", "aac", "/work/marker.mp4", timeout=60)
        self.marker = self.spawn("source-Game", "mpv", "--no-config", "--vo=gpu", "--gpu-context=wayland",
                                 "--ao=pulse", "--audio-client-name=Game", "--audio-device=pulse/lab_output",
                                 "--stop-playback-on-init-failure=yes", "--fullscreen", "--osc=no",
                                 "--input-ipc-server=/work/mpv.sock", "--no-input-default-bindings",
                                 "--loop-file=inf", "/work/marker.mp4")
        wait_for(lambda: Path("/work/mpv.sock").is_socket(), "mpv IPC", 15)

    def mpv_stats(self):
        values = {}
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(1)
            s.connect("/work/mpv.sock")
            stream = s.makefile("rwb")
            for n, prop in enumerate(("frame-drop-count", "vo-delayed-frame-count")):
                stream.write(json.dumps({"command": ["get_property", prop], "request_id": n}).encode() + b"\n")
                stream.flush()
                while True:
                    reply = json.loads(stream.readline())
                    if reply.get("request_id") == n:
                        values[prop] = reply.get("data")
                        break
        return values

    # ---- subjects -------------------------------------------------------------------------------------------
    def start_unified(self):
        (WORK / "tokens").mkdir(mode=0o700)
        self.core = self.spawn("core", CORE, "serve", SOCKET, "--backend", "gsr", "--gsr-bin", "/bench/engine-unified.sh",
                               "--clips-dir", str(self.clips), "--token-dir", "/work/tokens",
                               "--settings-file", "/work/settings", "--replay-seconds", str(REPLAY))
        wait_for(lambda: Path(SOCKET).is_socket(), "Core socket", 20)
        self.listen()
        for command in ("set audio_routing legacy", "set system_audio on", "set mic off", "set container mp4",
                        "set codec h264", f"set fps {FPS}", f"set video_bitrate_kbps {KBPS}", "set audio_codec aac"):
            self.req(command, "ok")
        self.req("start", "ok", timeout=75)
        wait_for(lambda: self.state("capture-state").get("replay_active"), "replay active", 20)
        if SUBJECT == "unified-app":
            self.app = self.spawn("app", APP, "--core", SOCKET, "--clips-dir", str(self.clips))
            time.sleep(4)
            # Hide the dashboard on workspace 2 so the captured output keeps showing the marker, as when gaming.
            self.hide_ui()

    def hide_ui(self):
        # Park every non-mpv window on workspace 2 so the captured output keeps showing the marker, as when gaming.
        sock = wait_for(lambda: next(RUNTIME.glob("sway-ipc.*.sock"), None), "sway IPC", 10)
        # Exit 2 means no window matched (the legacy app starts in the tray); that is fine.
        subprocess.run(["swaymsg", "-s", str(sock), '[app_id="^(?!mpv$).*"] move container to workspace 2'], timeout=5,
                       capture_output=True)
        run("swaymsg", "-s", str(sock), "workspace 1", timeout=5)

    def start_legacy_engine(self):
        # Diagnostic: the legacy engine alone, with the argv the legacy app passes (engine-legacy.sh drops the plugin
        # when the config says "no_plugin"). Saves use GSR's SIGUSR1.
        self.core = None
        os.makedirs("/tmp/bench-ipc", mode=0o700, exist_ok=True)
        plugin = ["-p", "/legacy/plugins/libshadowless-overlay.so", "-cursor", "no"]
        self.app = self.spawn("engine-direct", "/legacy/engine/gpu-screen-recorder", "-w", "portal", "-f", str(FPS),
                              "-k", "h264", "-c", "mp4", "-ac", "aac", "-ab", "0", "-fallback-cpu-encoding", "no",
                              *plugin, "-a", "default_output", "-bm", "cbr", "-q", str(KBPS), "-r", str(REPLAY),
                              "-restart-replay-on-save", "no", "-o", str(self.clips), "-ipc", "/tmp/bench-ipc/gsr.sock",
                              SHADOWLESS_OVERLAY_SOCKET="/tmp/bench-ipc/overlay.sock")
        wait_for(lambda: self.engine_pid(), "legacy recorder", 40)

    def engine_pid(self):
        return next((pid for pid, (exe, _) in processes().items() if exe == "/legacy-engine/gpu-screen-recorder.bin"), None)

    def start_legacy(self):
        conf = Path(os.environ["XDG_CONFIG_HOME"]) / "Shadowless"
        conf.mkdir(parents=True)
        (conf / "Shadowless.conf").write_text(f"""[General]
source=portal
codec=h264
container=mp4
fps={FPS}
bufferSeconds={REPLAY}
bitrateMbps={KBPS // 1000}
captureCursor=true
systemAudio=true
microphone=false
outputDirectory={self.clips}
continuousRecording=false
organizeByGame=false
separateAudioTracks=false

[audio]
codec=aac
applicationMode=false
dynamicApplicationMode=false

[startup]
startReplayOnLaunch=true
launchAtLogin=false

[discord]
presence=false

[overlay]
indicator=false

[compression]
idle=false
""")
        env = {"XDG_CURRENT_DESKTOP": "KDE", "QT_QPA_PLATFORM": "wayland", "LD_LIBRARY_PATH": "/legacy/lib",
               "QT_PLUGIN_PATH": "/legacy/lib/qt6/plugins"}
        self.legacy_env = env
        self.core = None
        self.app = self.spawn("app", LEGACY_APP, "--background", **env)
        wait_for(lambda: any(exe == "/legacy-engine/gpu-screen-recorder.bin" for exe, _ in processes().values()),
                 "legacy recorder", 40)
        time.sleep(4)
        self.hide_ui()

    # ---- measurement ----------------------------------------------------------------------------------------
    def roles(self):
        return {pid: ROLES[exe] for pid, (exe, _) in processes().items() if exe in ROLES}

    def sampler(self):
        start = time.monotonic()
        while not self.stop_sampling.is_set():
            row = {"t": round(time.monotonic() - start, 3), "procs": {}}
            for pid, role in self.roles().items():
                try:
                    row["procs"][f"{role}:{pid}"] = proc_sample(pid)
                except (OSError, TypeError, ValueError):
                    pass
            try:
                row["mpv"] = self.mpv_stats()
            except (OSError, ValueError):
                row["mpv"] = None
            self.out["samples"].append(row)
            self.stop_sampling.wait(1)

    def save_once(self):
        before = set(self.clips.rglob("*.mp4"))
        t0 = time.monotonic()
        if SUBJECT == "legacy-engine":
            os.kill(self.engine_pid(), signal.SIGUSR1)
        if SUBJECT == "legacy":
            run(LEGACY_APP, "--save", timeout=10, env=os.environ | self.legacy_env)
            path = wait_for(lambda: next(iter(set(self.clips.rglob("*.mp4")) - before), None), "legacy clip", 30)
            appeared = time.monotonic() - t0

            def complete():
                probe = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0",
                                        str(path)], capture_output=True, timeout=5)
                return probe.returncode == 0 and probe.stdout.strip() not in (b"", b"N/A")
            wait_for(complete, "legacy clip complete", 30)
        elif SUBJECT == "legacy-engine":
            path = wait_for(lambda: next(iter(set(self.clips.rglob("*.mp4")) - before), None), "engine clip", 30)
            appeared = time.monotonic() - t0
            time.sleep(3)
        else:
            self.req("save", "ok", timeout=75)
            path = self.published()
            appeared = None
        return {"seconds": round(time.monotonic() - t0, 3), "appeared_s": appeared and round(appeared, 3),
                "file": path.name, "bytes": path.stat().st_size}

    def execute(self):
        try:
            self.setup()
            self.start_marker()
            self.wait_apps("Game")
            {"legacy": self.start_legacy, "legacy-engine": self.start_legacy_engine}.get(SUBJECT, self.start_unified)()
            time.sleep(REPLAY + 5)                       # buffer full before measuring
            workers = [self.spawn(f"cpu-load-{n}", "nice", "-n", "5", "bash", "-c", "while :; do :; done")
                       for n in range(CONFIG.get("load", 0))]
            thread = threading.Thread(target=self.sampler, daemon=True)
            thread.start()
            time.sleep(CONFIG.get("measure", 60))
            for n in range(CONFIG.get("saves", 5)):
                self.out["saves"].append(self.save_once())
                time.sleep(4)
            self.stop_sampling.set()
            thread.join(timeout=5)
            for worker in workers:
                worker.stop()
            for clip in self.clips.rglob("*.mp4"):
                os.link(clip, OUT / "clips" / clip.name)
        except Exception as error:  # noqa: BLE001 - recorded, run is marked failed
            import traceback
            traceback.print_exc()
            self.out["errors"].append(str(error))
        finally:
            self.stop_sampling.set()
            self.shutdown()
            (OUT / "bench.json").write_text(json.dumps(self.out))

    def shutdown(self):
        t0 = time.monotonic()
        try:
            if SUBJECT == "legacy-engine":
                self.app.stop()
            elif SUBJECT == "legacy":
                run(LEGACY_APP, "--quit", timeout=10, env=os.environ | self.legacy_env)
                self.app.proc.wait(timeout=30)
            else:
                if getattr(self, "app", None):
                    self.app.stop()
                self.req("stop", "ok", timeout=40)
                self.req("quit", "bye", timeout=15)
                self.core.proc.wait(timeout=20)
        except Exception as error:  # noqa: BLE001
            self.out["errors"].append(f"shutdown: {error}")
        self.out["shutdown_s"] = round(time.monotonic() - t0, 3)
        time.sleep(1)
        self.out["leaked_after_quit"] = sorted({exe for exe, _ in processes().values() if exe in ROLES})
        self.out["runtime_leftovers"] = sorted(str(p.relative_to(RUNTIME)) for p in RUNTIME.rglob("*")
                                               if "shadowless" in p.name.lower() or "gsr" in p.name.lower())
        self.out["tmp_leftovers"] = sorted(str(p) for p in Path("/tmp").rglob("*")
                                           if "shadowless" in p.name.lower() or "gsr" in p.name.lower())
        for child in reversed(self.children):
            try:
                child.stop()
            except Exception:  # noqa: BLE001
                pass


if __name__ == "__main__":
    Bench().execute()
