"""Start private services and exercise Core inside one scenario's PID namespace."""
from collections import Counter
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import traceback
import urllib.parse

from media import output, run
import overlays
from route import omitted_route
from scenarios import (EXCLUDED_HZ, OVERFLOW_APP, OVERFLOW_HZ, OWNER_APPS, OWNER_MIC_HZ,
                       MIC_MUTE_SECONDS, RECORD_SECONDS, REPLAY_SECONDS, entries)

CORE = "/bundle/bin/shadowless-core"
GROUP_RULES = urllib.parse.quote(json.dumps(
    [{"match": f"exact:{name}", "group": name.lower()} for name in ("Game", "Chat", "Music")],
    separators=(",", ":")), safe="")
APP = "/bundle/bin/shadowless-app"
ENGINE = "/bundle/engine/gpu-screen-recorder"
WRAPPER = "/harness/engine.sh"
SOCKET = "/work/xdg/core.sock"
RUNTIME = Path("/work/xdg")
WORK = Path("/work")
OUT = Path("/out")


def wait_for(probe, label, seconds=12):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        try:
            value = probe()
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            value = None
        if value:
            return value
        time.sleep(0.12)
    raise RuntimeError(f"Timed out waiting for {label}")


def processes():
    result = {}
    for proc in Path("/proc").glob("[0-9]*"):
        try:
            exe = (proc / "exe").readlink()
            fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
            result[int(proc.name)] = (str(exe), fields[19])
        except (OSError, IndexError):
            continue
    return result


def rss(pid):
    try:
        status = Path(f"/proc/{pid}/status").read_text()
        return int(re.search(r"^VmRSS:\s+(\d+)", status, re.M)[1])
    except (OSError, TypeError):
        return None


class Child:
    def __init__(self, args, log, env):
        with log.open("ab") as stream:
            self.proc = subprocess.Popen(args, env=os.environ | env, stdin=subprocess.DEVNULL,
                                         stdout=stream, stderr=subprocess.STDOUT)
        try:
            self.fd = os.pidfd_open(self.proc.pid)
        except ProcessLookupError:
            self.fd = None

    def stop(self):
        proc, fd = self.proc, self.fd
        forced = False
        try:
            if proc.poll() is None and fd is not None:
                signal.pidfd_send_signal(fd, signal.SIGTERM)
                try:
                    proc.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    forced = True
                    signal.pidfd_send_signal(fd, signal.SIGKILL)
                    proc.wait(timeout=3)
        except ProcessLookupError:
            proc.wait(timeout=3)
        finally:
            if fd is not None:
                os.close(fd)
                self.fd = None
        return not forced


class Session:
    def __init__(self, number):
        self.number = number
        self.owner = number in (7, 8, 9)
        self.sources = {}
        self.game = "osu!" if self.owner else "Game"
        self.logs = OUT / "logs" / str(number)
        # Scenario 10 publishes into a 256 MiB tmpfs (run.sh) so the save-time track combination has no room.
        self.core_media = Path("/media/clips") if number == 10 else self.logs / "core-media"
        self.core_media.mkdir(mode=0o700)
        self.children = []
        self.baseline = processes()
        self.core = None
        self.events = None
        self.event_stream = None
        self.finished = threading.Event()
        self.samples = []
        self.result = {"checks": {}, "attempts": {}, "errors": []}
        os.environ["E2E_LOGS"] = str(self.logs)

    def spawn(self, label, *args, **env):
        child = Child(args, self.logs / f"{label}.log", env)
        self.children.append(child)
        return child

    def log(self, text):
        with (self.logs / "requests.log").open("a") as stream:
            print(f"{time.monotonic():.3f} {text}", file=stream)

    def req(self, command, expect=None, timeout=25):
        self.log(f"> {command}")
        reply = output(CORE, "req", SOCKET, command, timeout=timeout).decode().strip()
        self.log(f"< {reply}")
        if expect is not None and (reply != expect if expect == "ok" else not reply.startswith(expect)):
            raise RuntimeError(f"{command}: {reply}")
        return reply

    def state(self, command):
        return json.loads(self.req(command, command + " ").split(" ", 1)[1])

    def graph(self, label=None):
        graph = json.loads(output("pw-dump", timeout=4))
        if label:
            (self.logs / f"graph-{label}.json").write_text(json.dumps(graph, indent=2))
        return graph

    def listen(self):
        self.events = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.events.settimeout(2)
        self.events.connect(SOCKET)
        self.events.sendall(b"subscribe\n")
        self.event_stream = self.events.makefile("rb")
        if self.event_stream.readline(8192) != b"ok\n":
            raise RuntimeError("Core refused subscription")

    def published(self):
        deadline = time.monotonic() + 55
        while time.monotonic() < deadline:
            self.events.settimeout(max(.01, deadline - time.monotonic()))
            line = self.event_stream.readline(8192).decode().strip()
            self.log(f"EVENT {line}")
            if self.number == 10 and line.startswith("event audio-layout-unavailable "):
                self.result["checks"]["Core kept the original when combining had no room"] = "free space" in line
                continue
            if not line or line.startswith("event audio-layout-unavailable "):
                raise RuntimeError(f"Core publication failed: {line or 'event socket closed'}")
            if line.startswith("event clip "):
                path = Path(line.removeprefix("event clip ")).resolve(strict=True)
                if not path.is_relative_to(self.core_media) or path.suffix != ".mp4":
                    raise RuntimeError(f"Unexpected clip path: {path}")
                return path
        raise RuntimeError("Core did not publish the clip")

    def setup(self):
        config = Path(os.environ["XDG_CONFIG_HOME"])
        pw = config / "pipewire/pipewire.conf.d"
        wp = config / "wireplumber/wireplumber.conf.d"
        hypr = config / "hypr"
        portal = config / "xdg-desktop-portal"
        for directory in pw, wp, hypr, portal:
            directory.mkdir(parents=True)
        (hypr / "xdph.conf").write_text(
            "screencopy {\n  custom_picker_binary = /harness/portal-recipe/picker.sh\n}\n")
        (portal / "portals.conf").write_text("[preferred]\ndefault=hyprland\n")
        (pw / "10-e2e.conf").write_text("""context.objects = [
          { factory = adapter
            args = { factory.name = support.null-audio-sink node.name = lab_output
              node.description = "Test Output" media.class = Audio/Sink
              audio.position = [ FL FR ] object.linger = true } }
          { factory = adapter
            args = { factory.name = support.null-audio-sink node.name = lab_headset
              node.description = "Test Headset" media.class = Audio/Sink
              audio.position = [ FL FR ] object.linger = true } }
          { factory = adapter
            args = { factory.name = support.null-audio-sink node.name = lab_mic_feed
              node.description = "Test Mic Feed" media.class = Audio/Sink
              audio.position = [ FL FR ] object.linger = true } }
        ]
        """)
        (wp / "90-e2e.conf").write_text("""wireplumber.profiles = { main = {
          monitor.alsa = disabled, monitor.alsa-midi = disabled, monitor.bluez = disabled,
          monitor.bluez-midi = disabled, monitor.libcamera = disabled, monitor.v4l2 = disabled
        } }
        """)
        if not os.environ["DBUS_SESSION_BUS_ADDRESS"].startswith("unix:path=/work/xdg/bus"):
            raise RuntimeError("Unexpected session D-Bus address")
        os.environ.update(PIPEWIRE_REMOTE="pipewire-0", PULSE_SERVER="unix:/work/xdg/pulse/native",
                          PULSE_SINK="lab_output", NO_AT_BRIDGE="1")

        (WORK / "sway.conf").write_text("xwayland disable\noutput * mode 1280x720@60Hz\n")
        self.spawn("sway", "sway", "-c", "/work/sway.conf", WLR_BACKENDS="headless",
                   WLR_RENDERER="gles2", WLR_RENDER_DRM_DEVICE=os.environ["E2E_RENDER_NODE"],
                   WLR_LIBINPUT_NO_DEVICES="1", WLR_HEADLESS_OUTPUTS="1")
        wayland = wait_for(lambda: next((p for p in RUNTIME.glob("wayland-*") if p.is_socket()), None),
                           "private Wayland display")
        os.environ.update(WAYLAND_DISPLAY=wayland.name, XDG_CURRENT_DESKTOP="Hyprland")

        self.spawn("pipewire", "pipewire")
        wait_for(lambda: (RUNTIME / "pipewire-0").is_socket(), "PipeWire")
        self.spawn("wireplumber", "wireplumber")
        self.spawn("pipewire-pulse", "pipewire-pulse", PIPEWIRE_DEBUG="3")
        wait_for(lambda: (RUNTIME / "pulse/native").is_socket(), "PipeWire-Pulse")
        wait_for(lambda: "lab_mic_feed" in output("pactl", "list", "short", "sinks", timeout=2).decode(),
                 "null sinks")
        self.plug_mic()
        if self.number == 9:
            self.plug_usb()
        run("pactl", "set-default-sink", "lab_output")
        run("pactl", "set-default-source", "lab_mic")
        self.graph("initial")

        self.spawn("xdph", "/usr/lib/xdg-desktop-portal-hyprland")
        wait_for(lambda: b"true" in output(
            "gdbus", "call", "--session", "--dest", "org.freedesktop.DBus",
            "--object-path", "/org/freedesktop/DBus",
            "--method", "org.freedesktop.DBus.NameHasOwner",
            "org.freedesktop.impl.portal.desktop.hyprland", timeout=2), "Hyprland portal backend")
        self.spawn("xdp", "/usr/lib/xdg-desktop-portal", "-r")
        # Probe the actual ScreenCast interface, not just the portal bus name.
        def screencast_ready():
            probe = subprocess.run(
                ["gdbus", "call", "--session", "--dest", "org.freedesktop.portal.Desktop",
                 "--object-path", "/org/freedesktop/portal/desktop",
                 "--method", "org.freedesktop.DBus.Properties.Get",
                 "org.freedesktop.portal.ScreenCast", "version"],
                capture_output=True, timeout=2)
            return probe.returncode == 0

        wait_for(screencast_ready, "ScreenCast portal interface")
        with (self.logs / "engine-info.log").open("wb") as info:
            run(WRAPPER, "--info", stdout=info, stderr=subprocess.STDOUT, timeout=20)
        info = (self.logs / "engine-info.log").read_text(errors="replace").splitlines()
        needed = {"display_server|wayland", "vendor|nvidia", "portal"}
        if self.number not in (12, 13):
            needed |= {"shadowless_dynamic_audio|1", "shadowless_audio_ready|1",
                       "shadowless_audio_terminal_inventory|1"}
        if self.number == 13:
            needed.add("shadowless_capture_overlays|1")
        if self.number == 11:
            needed.add("shadowless_dynamic_audio_max_apps|2")
        if not needed.issubset(info):
            raise RuntimeError(f"GSR startup capabilities missing: {sorted(needed - set(info))}")
        self.result["checks"]["patched Wayland portal engine probed"] = True

    def plug_usb(self):
        """A hot-pluggable output device (the selected one in scenario 9): a module, unlike the config sinks."""
        self.usb_module = output("pactl", "load-module", "module-null-sink", "sink_name=lab_usb",
                                 'sink_properties="device.description=\'Test USB Output\'"', timeout=5).decode().strip()
        wait_for(lambda: "lab_usb" in output("pactl", "list", "short", "sinks", timeout=2).decode(), "lab_usb sink")

    def plug_mic(self):
        self.mic_module = output("pactl", "load-module", "module-remap-source", "master=lab_mic_feed.monitor",
                                 "source_name=lab_mic", 'source_properties="device.description=\'Test Mic\'"',
                                 timeout=5).decode().strip()
        wait_for(lambda: "lab_mic" in output("pactl", "list", "short", "sources", timeout=2).decode(), "lab_mic source")
        run("pactl", "set-default-source", "lab_mic")

    def source(self, name, hz, sink="lab_output"):
        return self.spawn(f"source-{name}", "ffmpeg", "-nostdin", "-v", "error", "-re",
                          "-f", "lavfi", "-i", f"sine=f={hz}:r=48000", "-ac", "2",
                          "-f", "pulse", "-name", name, "-stream_name", f"{name} stream", sink)

    def move_app(self, name, sink):
        """Move one application's playback stream to another output, as a user switching devices would."""
        for block in output("pactl", "list", "sink-inputs", timeout=5).decode().split("Sink Input #")[1:]:
            if f'application.name = "{name}"' in block:
                run("pactl", "move-sink-input", block.split()[0], sink)
                return True
        return False

    def wait_apps(self, *names):
        wait_for(lambda: set(names).issubset(output(WRAPPER, "--list-application-audio", timeout=5)
                                             .decode().splitlines()), "applications " + ", ".join(names))

    def start_sources(self):
        run("ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            "color=black:s=480x270:r=30:d=125",
            "-f", "lavfi", "-i",
            "aevalsrc='0.14*sin(2*PI*440*t)+0.32*sin(2*PI*2400*t)*lt(mod(t,2),0.20)':s=48000:d=125",
            "-f", "lavfi", "-i", "testsrc2=s=96x54:r=30:d=125",
            "-filter_complex", "[0:v][2:v]overlay=x='mod(n*4,384)':y=16,"
            "drawbox=c=white:t=fill:enable='lt(mod(t,2),0.20)'[video]",
            "-map", "[video]", "-map", "1:a",
            "-c:v", "libx264", "-preset", "ultrafast", "-threads", "2", "-ac", "2", "-c:a", "aac",
            "/work/marker.mp4", timeout=35)
        self.marker = self.spawn(
            "source-Game", "mpv", "--no-config", "--vo=gpu", "--gpu-context=wayland",
            "--ao=pulse", f"--audio-client-name={self.game}", "--audio-device=pulse/lab_output",
            "--stop-playback-on-init-failure=yes", "--fullscreen", "--osc=no",
            "--no-input-default-bindings", "--loop-file=inf", "/work/marker.mp4")
        if self.number in (12, 13):
            if self.number == 12:
                self.start_mic()
            return
        if self.owner:
            for name, hz in OWNER_APPS.items():
                if name not in (self.game, "Zen"):
                    sink = ("lab_usb" if self.number == 9 else "lab_headset") if name == "spotify" else "lab_output"
                    self.sources[name] = self.source(name, hz, sink)
            self.start_mic()
            self.wait_apps(*(name for name in OWNER_APPS if name != "Zen"))
            return
        self.source("Chat", 660)
        if self.number not in (3, 11):
            self.source("Music", 880)
        if self.number == 2:
            self.start_mic()
        self.wait_apps("Game", "Chat", *([] if self.number in (3, 11) else ["Music"]))

    def start_mic(self):
        run("ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            f"sine=f={OWNER_MIC_HZ}:r=48000:d=100", "-ac", "2", "/work/mic.wav")
        self.spawn("source-Mic", "pw-cat", "--playback", "--target", "lab_mic_feed",
                   "--properties", '{"node.virtual":true,"node.name":"e2e-mic-feed"}', "/work/mic.wav")

    def sample(self):
        start = time.monotonic()
        while not self.finished.is_set():
            engine_ids = [p for p, identity in processes().items() if identity[0] == ENGINE]
            self.samples.append({"seconds": round(time.monotonic() - start, 3),
                                 "core_kib": rss(self.core.proc.pid),
                                 "engine_kib": rss(engine_ids[0]) if len(engine_ids) == 1 else None,
                                 "engine_pids": engine_ids})
            self.finished.wait(1)

    def start_core(self):
        (WORK / "tokens").mkdir(mode=0o700)
        self.core = self.spawn("core", CORE, "serve", SOCKET, "--backend", "gsr",
                               "--gsr-bin", WRAPPER, "--clips-dir", str(self.core_media),
                               "--token-dir", "/work/tokens", "--settings-file", "/work/settings",
                               "--replay-seconds", str(REPLAY_SECONDS),
                               E2E_DUAL_DEVICE="1" if self.number == 12 else "0")
        wait_for(lambda: Path(SOCKET).is_socket(), "Core socket", 20)
        self.listen()
        if self.number in (12, 13):
            commands = [
                "set audio_mode individual", "set system_audio on",
                f"set mic {'on' if self.number == 12 else 'off'}",
                "set output_device default",
                *(("set input_device lab_mic", "set mic_mute off") if self.number == 12 else ()),
                "set audio_codec aac", "set container mp4", "set codec h264", "set fps 30",
            ]
            for command in commands:
                self.req(command, "ok")
            self.req("start", "ok", timeout=75)
            wait_for(lambda: self.state("capture-state")["replay_active"], "device replay capture")
            status = self.state("audio-effective")
            (self.logs / "audio-effective-start.json").write_text(json.dumps(status, indent=2))
            audio = status["effective"]
            expected_tracks = ["PC", "Microphone"] if self.number == 12 else ["PC"]
            self.result["checks"]["Core confirmed live device Dual"] = (
                audio["audio_mode"] == "dual" and audio["routing"] == "device"
                and audio["track_names"] == expected_tracks and not status["dynamic_audio_ready"])
            self.sampler = threading.Thread(target=self.sample, daemon=True)
            self.sampler.start()
            return
        if self.owner:
            # Migrated owner profile: explicit output device and microphone, real application names, no rules.
            selected = "lab_usb.monitor" if self.number == 9 else "lab_output.monitor"
            commands = [f"set output_device {selected}", "set system_audio on", "set mic on",
                        "set input_device lab_mic", "set mic_mute off", "set container mp4", "set codec h264",
                        "set fps 30", "set audio_mode individual"]   # 0.4: per-application tracks are a mode
            for command in commands:
                self.req(command, "ok")
            self.req("start", "ok", timeout=75)
            wait_for(lambda: self.state("capture-state").get("replay_active"), "owner-profile capture", 10)
            # 0.4 replaced automatic routing with explicit modes; 7 and 8 both request Individual tracks.
            try:
                wait_for(lambda: self.state("audio-effective").get("dynamic_audio_ready") is True, "dynamic capture", 10)
                self.result["checks"]["Core confirmed live dynamic capture"] = True
            except RuntimeError:
                self.result["checks"]["Core confirmed live dynamic capture"] = False
            (self.logs / "audio-effective-start.json").write_text(json.dumps(self.state("audio-effective"), indent=2))
            self.sampler = threading.Thread(target=self.sample, daemon=True)
            self.sampler.start()
            return
        if self.number == 10:
            excluded = json.dumps({"Music": {"game": False, "included": False}}, separators=(",", ":"))
            escaped = "".join(c if c.isascii() and (c.isalnum() or c in "._-:@") else f"%{ord(c):02X}" for c in excluded)
            for command in ("set audio_mode groups", "set audio_separate game,chat,music", "set system_audio on",
                            "set mic off", "set container mp4", "set codec h264", "set fps 30",
                            "set audio_app_choices " + escaped):
                self.req(command, "ok")
            self.req("start", "ok", timeout=75)
            wait_for(lambda: self.state("audio-effective").get("dynamic_audio_ready") is True
                     and self.state("capture-state").get("replay_active"), "dynamic capture", 10)
            self.result["checks"]["Core confirmed live dynamic capture"] = True
            (self.logs / "audio-effective-start.json").write_text(json.dumps(self.state("audio-effective"), indent=2))
            self.sampler = threading.Thread(target=self.sample, daemon=True)
            self.sampler.start()
            return
        if os.environ.get("E2E_GROUP_RULES") == "1":
            # Map the synthetic clients to their groups, as a user would in Settings.
            self.req("set audio_rules " + GROUP_RULES, "ok")
        for command in ("set audio_mode individual", "set system_audio on", "set container mp4",
                        "set codec h264", "set fps 30",
                        f"set mic {'on' if self.number == 2 else 'off'}"):
            self.req(command, "ok")
        if self.number == 2:
            self.req("set input_device lab_mic", "ok")
            self.req("set mic_mute off", "ok")
        if self.number == 11:
            self.exclude_apps("Music")
        self.req("start recording" if self.number == 5 else "start", "ok", timeout=75)
        # "start ok" precedes the engine's asynchronous audio-ready contract line; poll for it.
        active = "recording_active" if self.number == 5 else "replay_active"
        try:
            wait_for(lambda: self.state("audio-effective").get("dynamic_audio_ready") is True
                     and self.state("capture-state").get(active), "dynamic capture", 10)
        except RuntimeError:
            raise RuntimeError("Core did not confirm dynamic capture") from None
        effective = self.state("capture-effective")
        if not effective or effective.get("capture_source") != "portal":
            raise RuntimeError("Core did not select its default portal source")
        if self.number == 2:
            (self.logs / "pulse-source-outputs.txt").write_bytes(
                output("pactl", "list", "source-outputs", timeout=5))
        self.result["checks"]["Core confirmed live dynamic capture"] = True
        self.sampler = threading.Thread(target=self.sample, daemon=True)
        self.sampler.start()

    def save(self, entry, command="save"):
        self.req(command, "ok", timeout=75)
        path = self.published()
        destination = OUT / "clips" / (entry["label"] + ".mp4")
        # Keep Core's published path available until the app has used it.
        if self.number == 10:
            shutil.copy2(path, destination)   # different filesystem (tmpfs)
        else:
            os.link(path, destination)
        self.result["attempts"][entry["label"]] = {
            "actual_verdict": "published", "clip": str(destination.relative_to(OUT))}
        return entry, path

    @staticmethod
    def app_links(graph, name):
        nodes = {obj["id"]: obj["info"].get("props", {}) for obj in graph
                 if obj["type"] == "PipeWire:Interface:Node"}
        result = []
        for obj in graph:
            if obj["type"] != "PipeWire:Interface:Link":
                continue
            link = obj["info"]
            source = nodes.get(link["output-node-id"], {})
            target = nodes.get(link["input-node-id"], {})
            if (source.get("application.name") == name
                    and target.get("node.name", "").startswith("gsr-combined-")):
                result.append((obj["id"], link["props"]["object.serial"],
                               link["output-port-id"], link["input-port-id"], link["state"]))
        return result

    def cut_route(self, rejection):
        graph = self.graph("before-outage")
        links = self.app_links(graph, "Chat")
        if len(links) != 2:
            raise RuntimeError(f"Expected Chat's two engine-owned links, found {links}")
        before_files = set(self.core_media.rglob("*.mp4"))
        stderr = self.logs / "engine.stderr.log"
        offset = stderr.stat().st_size
        # The engine owns recovery. Destroy only its Chat links, and wait for
        # new link IDs with the same endpoints. External links would bypass
        # the engine's owned-link accounting and invalidate the test.
        for link_id, *_ in links:
            run("pw-link", "-d", str(link_id), timeout=4)
        expected_ports = {(a, b) for _, _, a, b, _ in links}
        old_serials = {serial for _, serial, *_ in links}

        def restored():
            current = self.app_links(self.graph(), "Chat")
            return {(a, b) for _, serial, a, b, state in current
                    if serial not in old_serials and state == "active"} == expected_ports

        wait_for(restored, "engine-owned Chat relink")
        self.graph("after-relink")
        reply = self.req("save", timeout=75)
        def route_evidence():
            with stderr.open("rb") as stream:
                stream.seek(offset)
                return omitted_route(stream.read().decode(errors="replace"), "Chat")

        evidence = route_evidence()
        if reply.startswith("err ") and not evidence:
            try:
                evidence = wait_for(route_evidence, "Chat route omission", 3)
            except RuntimeError:
                pass
        attempts = self.result["attempts"]
        attempts[rejection["label"]] = {
            "actual_verdict": "rejected" if reply.startswith("err ") else "unexpected acceptance",
            "reply": reply, "no_clip": set(self.core_media.rglob("*.mp4")) == before_files,
            "route_omission_evidence": evidence,
        }
        time.sleep(REPLAY_SECONDS + 5)

    def exclude_apps(self, *names):
        choices = {name: {"game": False, "included": False} for name in names}
        self.req("set audio_app_choices " + urllib.parse.quote(json.dumps(choices), safe=""), "ok")

    def exercise_overflow(self, plan):
        checks = self.result["checks"]
        stderr = self.logs / "engine.stderr.log"

        def logged(event, name):
            prefix = "shadowless-excluded-overflow" if event == "excluded-overflow" else f"shadowless-audio-{event}"
            tag = f'{prefix}: {{"name":"{name}"}}'
            return stderr.is_file() and tag in stderr.read_text(errors="replace")

        wait_for(lambda: self.state("audio-effective")["registered_stems"] == 2, "both stem slots occupied")
        self.graph("cap-full")
        checks["Two stems occupied before late sources"] = True
        self.sources["Music"] = self.source("Music", EXCLUDED_HZ)
        self.wait_apps("Music")
        wait_for(lambda: logged("excluded-overflow", "Music"), "Music exclusion diagnostic")
        self.sources[OVERFLOW_APP] = self.source(OVERFLOW_APP, OVERFLOW_HZ)
        self.wait_apps(OVERFLOW_APP)
        wait_for(lambda: logged("overflow", OVERFLOW_APP)
                 and self.state("audio-effective")["overflow_reported"] == 1, "fourth app reported as overflow")
        checks["Overflow reported for the fourth app"] = True
        wait_for(lambda: [link[-1] for link in self.app_links(self.graph(), OVERFLOW_APP)]
                 == ["active", "active"], "two active overflow links")
        before = self.graph("before-overflow-toggle")
        checks["Initially excluded app has no engine links or overflow report"] = (
            not self.app_links(before, "Music") and not logged("overflow", "Music"))
        checks["Fourth app has two active engine links"] = [
            link[-1] for link in self.app_links(before, OVERFLOW_APP)] == ["active", "active"]
        time.sleep(REPLAY_SECONDS + 4)
        first = self.save(plan[0])

        engines = {pid: identity for pid, identity in processes().items() if identity[0] == ENGINE}
        self.exclude_apps("Music", OVERFLOW_APP)
        wait_for(lambda: logged("excluded-overflow", OVERFLOW_APP)
                 and not self.app_links(self.graph(), OVERFLOW_APP), "live exclusion and removal of both links")
        self.graph("after-overflow-toggle")
        # Fill the replay buffer after the unlink so pre-toggle PCM falls outside the second clip.
        time.sleep(REPLAY_SECONDS + 4)
        self.wait_apps("Music", OVERFLOW_APP)
        second = self.save(plan[1])
        checks["Fourth app remained active after losing its engine links"] = (
            self.sources[OVERFLOW_APP].proc.poll() is None
            and not self.app_links(self.graph("post-toggle-save"), OVERFLOW_APP))
        checks["Both saves used the same engine process"] = len(engines) == 1 and all(
            processes().get(pid) == identity for pid, identity in engines.items())
        return [first, second]

    def exercise(self):
        plan = entries(self.number)
        paths = []
        # Replay saves below happen after the buffer covers more than REPLAY_SECONDS,
        # so their window starts after capture startup and exercises the replay trim.
        if self.number == 12:
            time.sleep(REPLAY_SECONDS - 5)
            self.req("set mic_mute on", "ok")
            time.sleep(MIC_MUTE_SECONDS)
            self.req("set mic_mute off", "ok")
            time.sleep(2)
            run("pactl", "set-default-sink", "lab_headset")
            self.result["checks"]["PC tone moved to new default output"] = self.move_app(self.game, "lab_headset")
            stderr = self.logs / "engine.stderr.log"
            wait_for(lambda: "shadowless-audio-default-output-changed" in stderr.read_text(errors="replace"),
                     "GSR default-output change", 5)
            self.result["checks"]["GSR observed the default-output switch"] = True
            time.sleep(5)
        elif self.number == 9:
            time.sleep(REPLAY_SECONDS + 1)
            # Selected output unplugged and replugged; the player's stream is moved back like a desktop would.
            run("pactl", "unload-module", self.usb_module)
            time.sleep(2)
            self.plug_usb()
            self.result["checks"]["spotify back on the replugged output"] = self.move_app("spotify", "lab_usb")
            time.sleep(2)
            # Microphone device disappears and returns.
            run("pactl", "unload-module", self.mic_module)
            time.sleep(3)
            self.plug_mic()
            time.sleep(2)
            # Discord's voice engine restarts its stream under the same name.
            self.result["checks"]["WEBRTC VoiceEngine stopped cleanly"] = self.sources["WEBRTC VoiceEngine"].stop()
            time.sleep(3)
            self.sources["WEBRTC VoiceEngine"] = self.source("WEBRTC VoiceEngine", OWNER_APPS["WEBRTC VoiceEngine"])
            self.wait_apps("WEBRTC VoiceEngine")
            time.sleep(3)
            (self.logs / "audio-effective-save.json").write_text(json.dumps(self.state("audio-effective"), indent=2))
        elif self.owner:
            time.sleep(4)
            # Device change: the music player moves from the headset to the selected output, and the default
            # output switches to the headset (stream follows its own target; capture must not lose it).
            self.result["checks"]["spotify moved between outputs"] = self.move_app("spotify", "lab_output")
            run("pactl", "set-default-sink", "lab_headset")
            time.sleep(4)
            zen = self.source("Zen", OWNER_APPS["Zen"])   # browser joins during replay ...
            self.wait_apps("Zen")
            time.sleep(8)
            self.result["checks"]["Zen left cleanly"] = zen.stop()   # ... and leaves
            time.sleep(5)
            (self.logs / "audio-effective-save.json").write_text(json.dumps(self.state("audio-effective"), indent=2))
        elif self.number in (1, 10):
            time.sleep(REPLAY_SECONDS + 4)
        elif self.number == 2:
            time.sleep(REPLAY_SECONDS - 2)
            self.req("set mic_mute on", "ok")
            time.sleep(MIC_MUTE_SECONDS)
            self.req("set mic_mute off", "ok")
            time.sleep(3)
        elif self.number == 3:
            time.sleep(REPLAY_SECONDS - 2)
            music = self.source("Music", 880)
            self.wait_apps("Music")
            time.sleep(3)
            self.result["checks"]["Music left cleanly"] = music.stop()
            time.sleep(3)
        elif self.number == 4:
            time.sleep(8)
            self.cut_route(plan.pop(0))
        elif self.number == 5:
            workers = [self.spawn(f"cpu-load-{n}", "nice", "-n", "5", "bash", "-c", "while :; do :; done")
                       for n in range(min(4, len(os.sched_getaffinity(0))))]
            time.sleep(RECORD_SECONDS)
            self.result["checks"]["CPU workers sustained recording"] = all(w.proc.poll() is None for w in workers)
            self.result["cpu_load_workers"] = len(workers)
            paths.append(self.save(plan.pop(), "stop"))
            for worker in workers:
                worker.stop()
        elif self.number == 6:
            time.sleep(REPLAY_SECONDS + 2)
            for entry in plan:
                paths.append(self.save(entry))
                time.sleep(2.1)
            plan.clear()
        elif self.number == 11:
            paths.extend(self.exercise_overflow(plan))
            plan.clear()
        elif self.number == 13:
            scene = overlays.scene(WORK)
            self.req("capture-overlays set " + json.dumps(scene), "ok")
            self.result["checks"]["Core returns the saved overlay scene"] = self.state("capture-overlays") == scene
            time.sleep(REPLAY_SECONDS + 2)
            screen_paths = [self.logs / f"screen-{index}.png" for index in range(3)]
            for screenshot in screen_paths:
                run("grim", "-o", "HEADLESS-1", str(screenshot))
                time.sleep(.25)
            self.result["checks"]["Capture overlays absent from compositor screenshots"] = all(
                overlays.inspect_screen(path) for path in screen_paths)
            paths.append(self.save(plan.pop(0)))
            self.req("stop", "ok", timeout=75)
            self.req("start recording", "ok", timeout=75)
            wait_for(lambda: self.state("capture-state")["recording_active"], "continuous recording")
            time.sleep(8)
            paths.append(self.save(plan.pop(0), "stop"))
        for entry in plan:
            paths.append(self.save(entry))
        if self.number not in (5, 13):
            self.req("stop", "ok", timeout=75)
        state = self.state("capture-state")
        self.state("audio-effective")
        self.result["checks"]["Core reports capture stopped"] = not (
            state["replay_active"] or state["recording_active"])
        self.marker.stop()
        for entry, path in paths:
            self.play(entry, path)
            path.unlink()
        if self.number == 6:
            # Core's short-lived capability probes can overlap the first samples; the
            # recording engine is the pid seen across samples and it must never change.
            seen = Counter(pid for sample in self.samples for pid in sample["engine_pids"] or ())
            self.result["checks"]["all saves used one engine process"] = (
                len([pid for pid, count in seen.items() if count > 1]) == 1)

    def play(self, entry, path):
        label = entry["label"]
        log = self.logs / f"app-{label}.log"
        child = self.spawn(f"app-{label}", APP, "--core", SOCKET, "--clips-dir", str(path.parent),
                           SHADOWLESS_DEBUG_PAGE=f"player:{path.name}", SHADOWLESS_TRACE_PLAYER="1")
        playback = False
        try:
            def started():
                if child.proc.poll() is not None:
                    raise RuntimeError(f"App exited: {child.proc.returncode}")
                text = log.read_text(errors="replace")
                times = re.findall(r"player-trace .*page=player .*time-pos=([0-9.]+)", text)
                return ("player: FILE_LOADED" in text and "player: PLAYBACK_RESTART" in text
                        and any(float(position) >= 0.4 for position in times))

            wait_for(started, "app player decoding " + label, 15)
            playback = True
        except RuntimeError as error:
            self.result["errors"].append(str(error))
        finally:
            stopped = child.stop()
            self.result["attempts"][label]["app_playback"] = playback
            self.result["attempts"][label]["app_graceful_exit"] = stopped and child.proc.returncode == 0

    def execute(self):
        graceful = False
        try:
            self.setup()
            self.start_sources()
            self.start_core()
            self.exercise()
        except Exception as error:
            traceback.print_exc()
            self.result["errors"].append(str(error))
        finally:
            self.finished.set()
            if hasattr(self, "sampler"):
                self.sampler.join(timeout=2)
            if self.core and self.core.proc.poll() is None:
                try:
                    state = self.state("capture-state")
                    if not isinstance(state, dict) or any(
                            not isinstance(state.get(key), bool) for key in ("replay_active", "recording_active")):
                        raise ValueError("Invalid capture-state reply")
                    if state["replay_active"] or state["recording_active"]:
                        self.req("stop", "ok", timeout=40)
                    self.req("quit", "bye", timeout=15)
                    graceful = self.core.proc.wait(timeout=15) == 0
                except (RuntimeError, OSError, ValueError, subprocess.SubprocessError) as error:
                    self.result["errors"].append(f"Core shutdown: {error}")
            if self.event_stream is not None:
                self.event_stream.close()
            if self.events is not None:
                self.events.close()
            for child in reversed(self.children):
                try:
                    graceful = child.stop() and graceful
                except (OSError, subprocess.SubprocessError) as error:
                    graceful = False
                    self.result["errors"].append(f"Child shutdown: {error}")
            remaining = {p: identity[0] for p, identity in processes().items()
                         if self.baseline.get(p) != identity}
            (self.logs / "lifecycle.json").write_text(json.dumps(
                {"graceful": graceful, "leaked": remaining, "rss": self.samples}, indent=2))
            (self.logs / "outcome.json").write_text(json.dumps(self.result, indent=2))


if __name__ == "__main__":
    Session(int(sys.argv[1])).execute()
