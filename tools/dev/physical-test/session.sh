#!/usr/bin/env bash
# Collect an owner-run production session. The Python implementation uses Linux
# peer credentials, pidfds and structured evidence without shell word splitting.
set -euo pipefail
exec python3 - "$(realpath -- "${BASH_SOURCE[0]}")" "$@" <<'PY'
import argparse
from collections import Counter
from datetime import datetime, timezone
import difflib
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import select
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time
from urllib.parse import quote_from_bytes, unquote


SCRIPT = Path(sys.argv[1])
RUNS = SCRIPT.parent / "runs"
CURRENT = RUNS / "current"
DIRS = ("home", "config", "state", "cache", "data", "logs", "evidence", "tmp")
ENV_DIRS = dict(zip(("HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME",
                     "XDG_CACHE_HOME", "XDG_DATA_HOME", "TMPDIR"),
                    ("home", "config", "state", "cache", "data", "tmp")))
RULE = Path("/etc/udev/rules.d/71-shadowless-input-access.rules")
PENDING = RULE.with_name(RULE.name + ".pending")
# The sampler ends by itself after this long and stops appending past this size (bounded evidence).
SAMPLER_LIMIT_S = 4 * 3600
SAMPLES_LIMIT_BYTES = 64 * 1024 * 1024
LEGACY_SOCKETS = ("shadowless-linux.sock", "captail-linux.sock")
SHELLS = {"dms", "quickshell", "qs"}
REJECTION = "Replay audio is incomplete. Restart replay to start a new buffer."
# 0201 names the Pulse client "gsr-microphone" and the stream "Shadowless
# microphone". 0408 increases buffering without adding an overrun message.
PULSE_OVERRUN = re.compile(r"\[(?:gsr-microphone|Shadowless microphone)\].*\boverrun recover read:", re.I)
OVERRUN = re.compile(r"\boverrun(?: recover)? read:|\b(?:audio|microphone|mic) overrun\b", re.I)
TIMESTAMP = re.compile(r"\b\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+Z\b")
LOG_ERROR = re.compile(r"\b(?i:panic(?:ked)?)\b|\bERROR\b")
SAVE = re.compile(r"save-([1-9][0-9]*)$")
TAG = "SHADOWLESS_PHYSICAL_RUN"
DECODE_MEMORY = 4 * 1024 * 1024 * 1024


class SessionError(Exception):
    pass


def dump(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def append(path, value):
    with path.open("a") as stream:
        stream.write(json.dumps(value) + "\n")


def records(path):
    if path.is_file():
        with path.open() as stream:
            return [json.loads(line) for line in stream]
    return []


def read(path):
    return path.read_text(errors="replace") if path.is_file() else ""


def run_tool(args, timeout=5, memory=None):
    # memory: address-space cap in bytes for heavy tools (ffmpeg), so a bad clip cannot exhaust the desktop.
    limit = (lambda: resource.setrlimit(resource.RLIMIT_AS, (memory, memory))) if memory else None
    try:
        result = subprocess.run(args, text=True, errors="replace", capture_output=True,
                                timeout=timeout, check=False, preexec_fn=limit)
        return result.returncode, result.stdout.strip(), result.stderr.strip()
    except (OSError, subprocess.TimeoutExpired) as error:
        return 1, "", str(error)


def runtime_dir():
    value = Path(os.environ.get("XDG_RUNTIME_DIR", ""))
    if not value.is_absolute() or not value.is_dir() or value.stat().st_uid != os.getuid():
        raise SessionError("Run from your desktop terminal with your XDG_RUNTIME_DIR set.")
    return value.resolve()


def peer(path):
    # Connection success is sufficient to refuse even if an instance is busy.
    # Treat unexpected errors (permissions, backlog, etc.) as unsafe to proceed.
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(0.5)
        try:
            client.connect(str(path))
        except OSError as error:
            if error.errno in (errno.ENOENT, errno.ECONNREFUSED):
                return None
            raise SessionError(f"Could not check {path}: {error}") from error
        return struct.unpack("3i", client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))[0]


def require_idle(runtime):
    for path in (runtime / "Shadowless/core.sock", *(runtime / name for name in LEGACY_SOCKETS)):
        if peer(path) is not None:
            raise SessionError(f"{path.name} answers. Quit the running Shadowless instance and try again.")


def process(path):
    try:
        fields = (path / "stat").read_text().rsplit(") ", 1)[1].split()
        if fields[0] == "Z":
            return None
        try:
            exe = os.readlink(path / "exe").removesuffix(" (deleted)")
        except OSError:
            exe = None
        return dict(pid=int(path.name), exe=exe, comm=read(path / "comm").strip(),
                    start_ticks=int(fields[19]))
    except (OSError, IndexError, ValueError):
        return None


def processes():
    return [item for path in Path("/proc").glob("[0-9]*") if (item := process(path))]


def private_dir(path):
    return path.is_dir() and not path.is_symlink() and path.stat().st_uid == os.getuid()


def run_directory(path):
    return private_dir(path) and stat.S_IMODE(path.stat().st_mode) == 0o700


class Run:
    def __init__(self, path, runtime):
        self.path = path
        self.runtime = runtime
        self.image = path / "Shadowless.AppImage"
        self.socket = runtime / "Shadowless/core.sock"
        self.overlay = self.socket.with_suffix(".sock.overlay")
        self.evidence = path / "evidence"
        self.logs = path / "state/Shadowless/logs"
        self.synthetic = (path / "synthetic").exists()
        self.acceptance_040 = (path / "acceptance-040").is_file()
        # Every process of the run (AppImage runtime, Core, app, overlay, engine, host tools) lives in this transient
        # systemd user scope, so cleanup is by cgroup identity, not by executable path.
        self.unit = f"shadowless-physical-{re.sub(r'[^A-Za-z0-9_.-]', '_', path.name)}.scope"

    def scope_pids(self):
        code, cgroup, _ = run_tool(["systemctl", "--user", "show", "-p", "ControlGroup", "--value", self.unit])
        if code or not cgroup.startswith("/"):
            return []
        try:
            return sorted(int(pid) for pid in read(Path("/sys/fs/cgroup" + cgroup) / "cgroup.procs").split())
        except (OSError, ValueError):
            return []

    def isolate(self):
        if not run_directory(self.path) or any(not run_directory(self.path / name) for name in DIRS):
            raise SessionError("Expected private run directories.")
        if not self.image.is_file() or self.image.is_symlink():
            raise SessionError("The run is missing its AppImage copy.")
        if read(self.path / "runtime").strip() != str(self.runtime):
            raise SessionError("Return to the desktop session where this run was prepared.")
        for key, name in ENV_DIRS.items():
            os.environ[key] = str(self.path / name)
        os.environ[TAG] = str(self.path)
        # Ignore AppImage redirects and inherited Shadowless development overrides.
        for key in list(os.environ):
            if (key.startswith("SHADOWLESS_") and key != TAG
                    or key in {"APPDIR", "APPIMAGE", "TARGET_APPIMAGE", "NO_CLEANUP"}):
                os.environ.pop(key)
        if (self.path / "extract").exists():
            os.environ.update(APPIMAGE_EXTRACT_AND_RUN="1", NO_CLEANUP="1")
        else:
            os.environ.pop("APPIMAGE_EXTRACT_AND_RUN", None)
        os.chdir(self.path)

    def ours(self, item):
        if not item or not item["exe"]:
            return False
        exe = Path(item["exe"])
        root = next((parent for parent in exe.parents
                     if (parent.parent in (Path("/tmp"), self.path / "tmp") and parent.name.startswith(".mount_"))
                     or (parent.parent == self.path / "tmp" and parent.name.startswith("appimage_extracted_"))), None)
        if root is None or not (root / "AppRun").is_file():
            return False
        try:
            env = (Path("/proc") / str(item["pid"]) / "environ").read_bytes().split(b"\0")
        except OSError:
            return False
        if os.fsencode(f"{TAG}={self.path}") not in env:
            return False
        return (os.fsencode(f"APPIMAGE={self.image}") in env
                and os.fsencode(f"APPDIR={root}") in env)

    def core(self):
        pid = peer(self.socket)
        if pid is None:
            raise SessionError("The run's Core socket is not answering.")
        item = process(Path("/proc") / str(pid))
        if not self.ours(item) or Path(item["exe"]).name != "shadowless-core":
            raise SessionError("The production socket belongs to another instance. Quit it yourself.")
        return item

    def req(self, command, timeout=5):
        try:
            exe = Path(self.core()["exe"])
        except SessionError as error:
            return 1, "", str(error)
        env = os.environ.copy()
        libraries = exe.parent.parent / "lib"
        env["LD_LIBRARY_PATH"] = str(libraries) + (
            ":" + env["LD_LIBRARY_PATH"] if env.get("LD_LIBRARY_PATH") else "")
        try:
            result = subprocess.run([exe, "req", self.socket, command], env=env,
                                    text=True, errors="replace", capture_output=True,
                                    timeout=timeout, check=False)
            reply = result.stdout.strip()
            return result.returncode or int(reply.startswith("err ")), reply, result.stderr.strip()
        except (OSError, subprocess.TimeoutExpired) as error:
            return 1, "", str(error)

    def clip_root(self):
        code, reply, error = self.req("clips-dir")
        if code or not reply.startswith("clips-dir "):
            raise SessionError(f"Could not resolve the run's recording folder: {reply or error}")
        root = Path(unquote(reply.removeprefix("clips-dir ")))
        if not root.is_absolute():
            raise SessionError("Core reported a relative recording folder.")
        root = root.resolve()
        if root == self.path or not root.is_relative_to(self.path):
            raise SessionError("Choose a recordings folder inside the current run.")
        append(self.evidence / "clip-roots.jsonl", str(root))
        return root

    def status(self, timeout):
        code, reply, error = self.req("status", timeout)
        if code and reply.startswith("err "):
            code, reply, error = self.req("capture-state", timeout)
        return response(code, reply, error, "status", "capture-state")

    def launch(self, verb, timeout, scope=False):
        command = [self.image, verb]
        if scope:
            command = ["systemd-run", "--user", "--scope", "--quiet", "--collect", f"--unit={self.unit}", "--", *command]
        with (self.path / "logs" / (verb.removeprefix("--") + ".log")).open("a") as log:
            try:
                return subprocess.run(command, stdin=subprocess.DEVNULL,
                                      stdout=log, stderr=log, timeout=timeout, check=False).returncode
            except subprocess.TimeoutExpired:
                return "timeout"
            except OSError as error:
                print(error, file=log)
                return str(error)


def response(code, reply, error, *prefixes):
    if not code:
        for prefix in (*prefixes, ""):
            if prefix and not reply.startswith(prefix + " "):
                continue
            try:
                return json.loads(reply.removeprefix(prefix + " ") if prefix else reply)
            except ValueError:
                continue
    return {"error": reply or error or "no JSON reply"}


def load_run(runtime):
    try:
        path = CURRENT.resolve(strict=True)
    except FileNotFoundError as error:
        raise SessionError("No production run yet. Use ./session.sh prepare APPIMAGE.") from error
    if path.parent != RUNS or not private_dir(path) or not (path / "production-session").is_file():
        raise SessionError("runs/current is not a private production session. Use ./session.sh prepare APPIMAGE.")
    run = Run(path, runtime)
    run.isolate()
    return run


def prepare(args, runtime):
    require_idle(runtime)
    if CURRENT.exists():
        previous_path = CURRENT.resolve()
        if (previous_path / "production-session").is_file():
            previous = Run(previous_path, runtime)
            sampling = (previous_path / "sampler-ready").exists() and not (previous_path / "sampler-done").exists()
            if owned_processes(previous) or mounts(previous) or sampling:
                raise SessionError("Stop the current production run before preparing another one.")
        elif previous_path.parent == RUNS and (previous_path / "socket-dir").is_file():
            raise SessionError("Stop the existing development test run with ./test.sh stop first.")
    source = Path(args.appimage)
    if not source.is_file():
        raise SessionError(f"AppImage file not found: {source}")
    path = Path(tempfile.mkdtemp(prefix=time.strftime("%Y%m%d-%H%M%S-"), dir=RUNS))
    run = Run(path, runtime)
    try:
        for name in DIRS:
            (path / name).mkdir(mode=0o700)
        shutil.copyfile(source, run.image)
        run.image.chmod(0o700)
        digest = hashlib.sha256()
        with run.image.open("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        dump(run.evidence / "appimage.json", {"source_name": source.name, "sha256": digest.hexdigest()})
        if args.legacy_config:
            if not Path(args.legacy_config).is_file():
                raise SessionError("Expected a regular legacy config file.")
            target = path / "config/Shadowless/Shadowless.conf"
            target.parent.mkdir()
            shutil.copyfile(args.legacy_config, target)
            # Migration keeps explicitly seeded values. Do not adopt the
            # owner's recordings folder or start replay from their preferences.
            clips = path / "home/Videos/Shadowless"
            clips.mkdir(parents=True)
            encoded = quote_from_bytes(os.fsencode(clips), safe="")
            target.with_name("core-settings").write_text(f"output_root={encoded} replay_on_launch=off\n")
        (path / "runtime").write_text(str(runtime) + "\n")
        (path / "production-session").touch()
        if args.synthetic:
            (path / "synthetic").touch()
        if args.acceptance_040:
            (path / "acceptance-040").touch()
        if os.environ.get("APPIMAGE_EXTRACT_AND_RUN"):
            (path / "extract").touch()
        pending = path / ".current"
        pending.symlink_to(path.name)
        pending.replace(CURRENT)
    except BaseException:
        shutil.rmtree(path)
        raise
    print(path)


def pipewire():
    code, output, error = run_tool(["pw-dump"])
    try:
        graph = json.loads(output) if not code else None
        if not isinstance(graph, list):
            raise ValueError(error or "no PipeWire graph")
    except ValueError as failure:
        return {"error": str(failure)}
    nodes = {item["id"]: item["info"].get("props", {}) for item in graph
             if item.get("type") == "PipeWire:Interface:Node" and item.get("info")}
    clients = {item["id"]: item["info"].get("props", {}) for item in graph
               if item.get("type") == "PipeWire:Interface:Client" and item.get("info")}
    links = [item["info"] for item in graph
             if item.get("type") == "PipeWire:Interface:Link" and item.get("info")]
    return {"nodes": len(nodes), "links": len(links), "properties": nodes, "clients": clients,
            "edges": [{"out": link.get("output-node-id"), "in": link.get("input-node-id"),
                       "owner": link.get("props", {}).get("client.id"), "state": link.get("state")}
                      for link in links]}


def listing(path):
    return sorted(entry.name for entry in path.iterdir()) if path.is_dir() else []


def mounts(run):
    # The runtime uses our private TMPDIR. Check /tmp as well in case a runtime
    # ignores TMPDIR. A mount there must be witnessed through a tagged process.
    witnessed = set(records(run.evidence / "mounts.jsonl"))
    witnessed.update(str(path) for path in (run.path / "tmp").glob(".mount_*"))
    return sorted(path for path in witnessed if os.path.lexists(path))


def inventory(root):
    files = {}
    for dirname, dirs, names in os.walk(root):
        base = Path(dirname)
        dirs[:] = sorted(name for name in dirs if not name.startswith(".") and not (base / name).is_symlink())
        for name in sorted(names):
            path = base / name
            # Recovery/staging lives in dot directories. Published metadata and
            # input sidecars are JSON, and other regular files must probe.
            if name.startswith(".") or path.suffix.lower() == ".json" or path.is_symlink():
                continue
            info = path.stat()
            if stat.S_ISREG(info.st_mode):
                files[str(path)] = [info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns]
    return files


def snapshot(run, name, graph=None):
    procs = processes()
    shell = sorted((p for p in procs if p["comm"] in SHELLS
                    or Path(p["exe"] or "").name in SHELLS), key=lambda p: p["pid"])
    dump(run.evidence / f"{name}.processes.json", procs)
    dump(run.evidence / f"{name}.desktop.json", shell)
    for label, path in (("tmp", Path("/tmp")), ("runtime", run.runtime),
                        ("shadowless-runtime", run.socket.parent), ("private-tmp", run.path / "tmp")):
        dump(run.evidence / f"{name}.{label}.json", listing(path))
    if graph is None:
        graph = pipewire()
    dump(run.evidence / f"{name}.pipewire.json", graph)
    return shell, graph


def clock_ticks(pid):
    fields = read(Path("/proc") / str(pid) / "stat").rsplit(") ", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def core_events(run, channel, deadline, pending):
    # Read while waiting for the next sample. The Core feed is a bounded stream
    # of short frames. Keep only the events used to corroborate the marks.
    while (delay := deadline - time.monotonic()) > 0:
        if not select.select([channel], [], [], delay)[0]:
            break
        chunk = channel.recv(65536)
        if not chunk:
            return b"", False
        pending += chunk
        while b"\n" in pending:
            frame, pending = pending.split(b"\n", 1)
            line = frame.decode(errors="replace")
            if line.startswith(("event clip ", "event interactive ", "event audio-app ")):
                append(run.evidence / "core-events.jsonl", {"t": time.time(), "line": line})
    return pending, True


def sample(run):
    with socket.socket(socket.AF_UNIX) as channel:
        channel.settimeout(1)
        subscribed = False
        try:
            core = run.core()
            channel.connect(str(run.socket))
            if struct.unpack("3i", channel.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))[0] == core["pid"]:
                channel.sendall(b"subscribe\n")
                subscribed = True
        except (OSError, SessionError) as error:
            print(f"Core subscription: {error}", file=sys.stderr)
        (run.path / "sampler-ready").touch()
        sample_loop(run, channel, subscribed)
    (run.path / "sampler-done").touch()


def sample_loop(run, channel, subscribed):
    previous = {}
    pending = b""
    deadline = time.monotonic() + SAMPLER_LIMIT_S
    while not (run.path / "stop-sampler").exists() and time.monotonic() < deadline:
        now = time.monotonic()
        if (run.evidence / "samples.jsonl").exists() and (run.evidence / "samples.jsonl").stat().st_size > SAMPLES_LIMIT_BYTES:
            print("Sampler: evidence size limit reached; sampling stopped.", file=sys.stderr)
            break
        metrics = []
        for item in processes():
            if not run.ours(item):
                continue
            pid = item["pid"]
            try:
                ticks = clock_ticks(pid)
                rss = re.search(r"^VmRSS:\s+(\d+)", read(Path("/proc") / str(pid) / "status"), re.M)
                if not rss:
                    continue
                key = (pid, item["start_ticks"])
                old_ticks, old_time = previous.get(key, (ticks, now))
                cpu = (100 * (ticks - old_ticks) / os.sysconf("SC_CLK_TCK") / (now - old_time)
                       if now > old_time else None)
                previous[key] = (ticks, now)
                metrics.append(dict(item, rss_kib=int(rss[1]), cpu_percent=cpu))
                for root in Path(item["exe"]).parents:
                    if root.parent == Path("/tmp") and root.name.startswith(".mount_"):
                        if str(root) not in records(run.evidence / "mounts.jsonl"):
                            append(run.evidence / "mounts.jsonl", str(root))
            except (OSError, IndexError, ValueError):
                continue
        append(run.evidence / "samples.jsonl",
               {"t": time.time(), "processes": metrics, "status": run.status(0.8)})
        if subscribed:
            try:
                pending, subscribed = core_events(run, channel, now + 2, pending)
            except OSError as error:
                print(f"Core subscription: {error}", file=sys.stderr)
                subscribed = False
        time.sleep(max(0, now + 2 - time.monotonic()))


def start(run, args):
    if (run.evidence / "baseline.processes.json").exists():
        raise SessionError("This run already started. Stop it and prepare a new run.")
    require_idle(run.runtime)
    for name in ("ffprobe", "ffmpeg") if not args.input_only else ():
        if not shutil.which(name):
            raise SessionError(f"Install {name} before the capture session.")
    config = run.path / "config/Shadowless/Shadowless.conf"
    if args.input_only:
        if config.exists() or RULE.exists() or RULE.is_symlink():
            raise SessionError("Input-only needs a fresh run without legacy config or an existing input grant.")
        (run.path / "input-only").touch()
    snapshot(run, "baseline")
    dump(run.evidence / "baseline.input.json", system_input_state())
    require_idle(run.runtime)
    try:
        result = run.launch("--background", 30, scope=True)
        dump(run.evidence / "launch.json", {"background_exit": result})
        if result != 0:
            raise SessionError(f"AppImage start failed ({result}). Stopped it; run verify for evidence.")
        run.core()
        root = run.clip_root()
    except BaseException:
        # Roll back a failed or interrupted start: nothing of the run may stay behind.
        stop_all(run)
        raise
    try:
        dump(run.evidence / "launch.json", {"background_exit": result, "core_ready": True, "clips_dir": str(root)})
        dump(run.evidence / "baseline.clips.json", inventory(root))
        with (run.path / "logs/sampler.log").open("a") as log:
            sampler = subprocess.Popen([SCRIPT, "_sample", str(run.path)], stdin=subprocess.DEVNULL,
                                       stdout=log, stderr=log, start_new_session=True)
        until = time.monotonic() + 3
        while sampler.poll() is None and not (run.path / "sampler-ready").exists() and time.monotonic() < until:
            time.sleep(0.05)
    except BaseException:
        stop_all(run)
        raise
    print(f"Started. Keep using session.sh in this terminal. Recording folder: {root}")


def overlay_state(run):
    frames = []
    try:
        core = run.core()
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(1)
            client.connect(str(run.overlay))
            if struct.unpack("3i", client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))[0] != core["pid"]:
                raise SessionError("The overlay socket belongs to another process.")
            with client.makefile() as stream:
                for _ in range(4):
                    frames.append(json.loads(stream.readline(65536)))
        return {"frames": frames}
    except (OSError, ValueError, SessionError) as error:
        return {"error": str(error), "frames": frames}


def acl_entries():
    """Named-user ACL entries on input event nodes (what uaccess grants and revoke must remove)."""
    nodes = sorted(str(p) for p in Path("/dev/input").glob("event*"))
    if not nodes:
        return []
    code, output, error = run_tool(["getfacl", "-n", "--omit-header", "--absolute-names", *nodes])
    if code and not output:
        return [f"error: {error}"]
    entries, node = [], None
    for line in output.splitlines():
        if line.startswith("# file: "):
            node = line.removeprefix("# file: ")
        elif re.match(r"user:\d+:", line):
            entries.append(f"{node} {line.split()[0]}")
    return entries


def system_input_state():
    return {"rule_present": RULE.exists() or RULE.is_symlink(),
            "pending_present": PENDING.exists() or PENDING.is_symlink(), "acl": acl_entries()}


def input_state(run):
    result = {"rule_present": RULE.exists() or RULE.is_symlink()}
    try:
        core = run.core()
        directory = Path("/proc") / str(core["pid"]) / "fd"
        targets = []
        for file in directory.iterdir():
            try:
                targets.append(os.readlink(file))
            except FileNotFoundError:
                continue
        if run.core() != core:
            raise SessionError("Core changed during the input snapshot.")
        result.update(pid=core["pid"], start_ticks=core["start_ticks"],
                      input_fds=sorted(path for path in targets if path.startswith("/dev/input/")))
    except (OSError, SessionError) as error:
        result["error"] = str(error)
    return result


def mark(run, label, name):
    if not label.strip():
        raise SessionError("Give the mark a label.")
    route_mark = label in {"app-join", "app-leave"} or (run.acceptance_040 and label == "discord")
    if name and not route_mark:
        raise SessionError("Only route marks accept an optional app name.")
    run.core()
    row = {"t": time.time(), "label": label, "status": run.status(2),
           "audio-effective": response(*run.req("audio-effective", 2), "audio-effective")}
    if route_mark:
        row.update(app=name, pipewire=pipewire(),
                   engine_pids=[item["pid"] for item in owned_processes(run)
                                if Path(item["exe"]).name.startswith("gpu-screen-recorder")])
    if label in {"altz-open", "altz-close"}:
        row["overlay"] = overlay_state(run)
    if run.acceptance_040 or label in {"player", "editor-export"}:
        row["files"] = inventory(run.clip_root())
    if run.acceptance_040:
        with tempfile.TemporaryDirectory(prefix="pending-mark-", dir=run.evidence) as pending:
            evidence = Path(pending) / "snapshot"
            evidence.mkdir()
            graph = row["pipewire"] if route_mark else pipewire()
            dump(evidence / "pipewire.json", graph)
            for log in sorted(run.logs.glob("*.log")):
                try:
                    with log.open("rb") as stream:
                        stream.seek(max(0, os.fstat(stream.fileno()).st_size - 64 * 1024))
                        tail = stream.read(64 * 1024)
                except FileNotFoundError:
                    continue
                (evidence / log.name).write_bytes(tail)
            row["snapshot"] = f"mark-{len(records(run.evidence / 'marks.jsonl')) + 1:03}"
            evidence.rename(run.evidence / row["snapshot"])
    if label in {"input-grant", "input-revoke"}:
        row["input"] = input_state(run)
    append(run.evidence / "marks.jsonl", row)
    print(f"Marked {label}.")


def owned_processes(run):
    return [item for item in processes() if run.ours(item)]


def send_signal(run, item, sig):
    # Pin process identity before the final validation to avoid PID reuse.
    try:
        fd = os.pidfd_open(item["pid"])
        try:
            current = process(Path("/proc") / str(item["pid"]))
            if current == item and run.ours(current):
                signal.pidfd_send_signal(fd, sig)
                return "sent"
        finally:
            os.close(fd)
    except ProcessLookupError:
        pass
    except OSError as error:
        return str(error)
    return "process exited or changed"


def wait_for_exit(run, until):
    while time.monotonic() < until:
        if (not owned_processes(run) and not mounts(run)
                and not any(os.path.lexists(p) for p in (run.socket, run.overlay))):
            break
        time.sleep(0.2)


def stop_all(run):
    if not (run.evidence / "baseline.processes.json").exists():
        print("This run has not started.")
        return
    path = run.evidence / "cleanup.json"
    if path.exists() and not owned_processes(run):
        print("Stop evidence already saved.")
        return
    started = time.monotonic()
    quit_result = "Core did not answer"
    quit_attempted = False
    try:
        run.core()
        try:
            run.clip_root()
        except SessionError as error:
            (run.path / "logs/recording-folder.log").write_text(str(error) + "\n")
        run.core()
        if any(peer(run.runtime / name) is not None for name in LEGACY_SOCKETS):
            raise SessionError("A legacy socket appeared. Skipped the AppImage quit verb.")
        quit_attempted = True
        quit_result = run.launch("--quit", max(0.1, 20 - (time.monotonic() - started)))
    except SessionError as error:
        quit_result = str(error)
    wait_for_exit(run, started + 20)
    leftovers = owned_processes(run)
    launch = json.loads(read(run.evidence / "launch.json") or "{}")
    owner_quit = (run.acceptance_040 and not quit_attempted and launch.get("core_ready") and not leftovers
                  and not mounts(run) and not run.scope_pids()
                  and not any(os.path.lexists(p) for p in (run.socket, run.overlay)))
    if owner_quit:
        quit_result = "already closed after successful launch"
    graceful = {"quit": quit_result, "quit_attempted": quit_attempted, "processes": leftovers, "mounts": mounts(run),
                "owner_quit": bool(owner_quit),
                "sockets": [str(p) for p in (run.socket, run.overlay) if os.path.lexists(p)]}
    escalations = []
    for sig, delay in ((signal.SIGTERM, 3), (signal.SIGINT, 1), (signal.SIGKILL, 2)):
        remaining = owned_processes(run)
        if not remaining:
            break
        for item in remaining:
            result = send_signal(run, item, sig)
            escalations.append({"signal": sig.name, "result": result, **item})
        wait_for_exit(run, time.monotonic() + delay)
    # Last resort by cgroup identity: whatever is still in the run's scope (AppImage runtime, host tools) ends here.
    scope_before_kill = run.scope_pids()
    if scope_before_kill:
        run_tool(["systemctl", "--user", "kill", "--signal=SIGKILL", run.unit])
        until = time.monotonic() + 3
        while run.scope_pids() and time.monotonic() < until:
            time.sleep(0.1)
    (run.path / "stop-sampler").touch()
    sampler_until = time.monotonic() + 3
    while ((run.path / "sampler-ready").exists() and not (run.path / "sampler-done").exists()
           and time.monotonic() < sampler_until):
        time.sleep(0.1)
    def load(name):
        source = run.evidence / name
        return json.loads(source.read_text()) if source.is_file() else None

    baseline = load("baseline.pipewire.json") or {}
    graph = pipewire()
    # PipeWire may remove the last portal links a moment after clients exit.
    for _ in range(3):
        if ("error" in graph or "nodes" not in baseline or time.monotonic() + 0.5 > started + 20
                or all(graph[key] == baseline[key] for key in ("nodes", "links"))):
            break
        time.sleep(0.5)
        graph = pipewire()
    shell, graph = snapshot(run, "stop", graph)
    diffs = []
    for name in ("tmp", "runtime", "shadowless-runtime", "private-tmp"):
        before = load(f"baseline.{name}.json")
        after = load(f"stop.{name}.json")
        if before is not None:
            diffs.extend(difflib.unified_diff([line + "\n" for line in before], [line + "\n" for line in after],
                                             fromfile="baseline/" + name, tofile="stop/" + name))
    (run.evidence / "cleanup.diff").write_text("".join(diffs))
    before_tmp = load("baseline.tmp.json") or []
    gsr_tmp = sorted(name for name in set(listing(Path("/tmp"))) - set(before_tmp)
                     if name.startswith(("shadowless-audio-", "shadowless-gsr-", "shadowless-kms-")))
    dump(path, {"graceful": graceful, "escalations": escalations,
                "remaining": {"processes": owned_processes(run), "mounts": mounts(run),
                              "sockets": [str(p) for p in (run.socket, run.overlay) if os.path.lexists(p)],
                              "gsr_tmp": gsr_tmp, "scope": run.scope_pids()},
                "scope_before_kill": scope_before_kill, "input_final": system_input_state(),
                "sampler_stopped": not (run.path / "sampler-ready").exists() or (run.path / "sampler-done").exists(),
                "shell_before": load("baseline.desktop.json"), "shell_after": shell,
                "pipewire_before": baseline, "pipewire_after": graph})
    print("Stopped. Run ./session.sh verify for the results.")


def packet_durations(path, needed, evidence, timeout):
    # Matroska frequently omits stream duration, even with valid indexed packets.
    # Stream ffprobe output into a temporary file so long clips stay bounded in RAM.
    with tempfile.TemporaryFile(mode="w+t") as packets, evidence.open("w") as errors:
        completed = subprocess.run(
            ["ffprobe", "-v", "error", "-show_packets", "-show_entries",
             "packet=stream_index,pts_time,duration_time", "-of", "compact=p=0", path],
            stdout=packets, stderr=errors, timeout=timeout, check=False)
        if completed.returncode:
            return {}
        packets.seek(0)
        bounds = {}
        for line in packets:
            fields = dict(field.split("=", 1) for field in line.strip().split("|") if "=" in field)
            try:
                index = int(fields["stream_index"])
                if index not in needed:
                    continue
                pts = float(fields["pts_time"])
                end = pts + float(fields.get("duration_time", "0").replace("N/A", "0"))
            except (ValueError, KeyError):
                continue
            first, last = bounds.get(index, (pts, end))
            bounds[index] = min(first, pts), max(last, end)
        return {index: last - first for index, (first, last) in bounds.items()}


def stream_title(stream):
    tags = {key.lower(): value for key, value in stream.get("tags", {}).items()}
    for key in ("title", "name", "handler_name"):
        title = tags.get(key, "").strip()
        if title and title not in {"SoundHandler", "VideoHandler"}:
            return title
    return ""


def inspect_clip(path, evidence, prefix):
    timeout = 600
    probe = evidence / (prefix + ".ffprobe.json")
    decode = evidence / (prefix + ".decode.log")
    info = {"path": str(path), "probe": probe.name, "decode": decode.name, "problems": []}
    problems = info["problems"]
    code, reply, error = run_tool(["ffprobe", "-v", "error", "-show_streams",
                                   "-show_format", "-of", "json", path], timeout)
    value = response(code, reply, error)
    dump(probe, value)
    if code or error or "error" in value:
        problems.append("ffprobe reported an error")
    streams = value.get("streams", [])
    video = [item for item in streams if item.get("codec_type") == "video"
             and not item.get("disposition", {}).get("attached_pic")]
    audio = [item for item in streams if item.get("codec_type") == "audio"]
    info["audio_titles"] = [stream_title(item) for item in audio]
    info["duration"] = value.get("format", {}).get("duration")
    durations = {}
    for stream in video + audio:
        try:
            duration = float(stream["duration"])
            if 0 < duration < float("inf"):
                durations[stream["index"]] = duration
        except (KeyError, ValueError):
            pass
    missing = {stream["index"] for stream in video + audio} - durations.keys()
    if missing:
        packet_log = evidence / (prefix + ".packets.log")
        info["packets"] = packet_log.name
        try:
            durations.update(packet_durations(path, missing, packet_log, timeout))
            if read(packet_log):
                problems.append("ffprobe reported packet errors")
        except (OSError, subprocess.TimeoutExpired):
            problems.append("could not read packet durations")
    info["stream_durations_s"] = durations
    if not video or not audio:
        problems.append("missing video or audio track")
    elif any(durations.get(item["index"], 0) <= 0 for item in video + audio):
        problems.append("missing video or audio duration")
    else:
        delta = abs(durations[video[0]["index"]] - max(durations[item["index"]] for item in audio))
        info["longest_audio_delta_s"] = round(delta, 4)
        if delta > 0.5:
            problems.append(f"video/audio duration delta {delta:.3f} s exceeds 0.5 s")
    # One stream per pass: decoding all streams together makes ffmpeg queue decoded video while it waits
    # for audio tracks that start late (an app that joins mid-clip), which reached >10 GiB on a real clip.
    maps = [f"0:{item['index']}" for item in video + audio] or ["0:v?", "0:a?"]
    lines, failed = [], False
    for stream in maps:
        # Keep the source timing: a variable-frame-rate capture rescaled to the null encoder's 1/fps time base makes
        # two close frames collide ("non monotonically increasing dts"), which is not a defect of the clip.
        code, reply, error = run_tool(["ffmpeg", "-nostdin", "-v", "error", "-i", path, "-map", stream,
                                       "-fps_mode", "passthrough", "-enc_time_base", "demux",
                                       "-sn", "-dn", "-f", "null", "-"], timeout, DECODE_MEMORY)
        lines.extend(value for value in (f"map={stream} exit={code}", reply, error) if value)
        failed = failed or bool(code or error or reply)
    decode.write_text("\n".join(lines) + "\n")
    if failed:
        problems.append("full decode reported errors")
    return info


def production_lines(run):
    lines = []
    for name in ("core", "app", "overlay", "engine"):
        for suffix in (".log.1", ".log"):
            path = run.logs / (name + suffix)
            lines.extend((path, number, line)
                         for number, line in enumerate(read(path).splitlines(), 1))
    return lines


def write_matches(run, name, matches):
    path = run.evidence / name
    path.write_text("".join(f"{source.relative_to(run.path)}:{line_no}: {line}\n"
                            for source, line_no, line in matches) or "No matching lines.\n")
    return path


def marked_clip_paths(run, files, saves):
    # The mark follows the physical keypress. Prefer publication events, which
    # Core sends after filing/remux, then use file order for older Core builds.
    events = list(dict.fromkeys(record["line"].removeprefix("event clip ")
                               for record in records(run.evidence / "core-events.jsonl")
                               if record["line"].startswith("event clip ")))
    published = [path for path in events if path in files]
    ordered = published if len(published) == len(files) else sorted(files, key=lambda path: files[path][-1])
    if len(ordered) != len(saves):
        return {}
    return {save["label"]: path for save, path in zip(saves, ordered)}


def route_names(graph, name, engine_pids):
    props = graph.get("properties", {})
    streams = {key for key, node in props.items()
               if node.get("media.class") == "Stream/Output/Audio"
               and name.casefold() in [str(node.get(field, "")).casefold() for field in
                                        ("application.name", "application.process.binary", "node.name")]}
    clients = graph.get("clients", {})

    def recorder(props):
        pid = props.get("application.process.id")
        if pid and engine_pids:
            return str(pid) in engine_pids
        return props.get("application.process.binary") in ("gpu-screen-recorder", "gpu-screen-recorder.bin")

    targets = {key for key, node in props.items()
               if recorder(node) or recorder(clients.get(str(node.get("client.id")), {}))}
    owners = {key for key, client in clients.items() if recorder(client)}
    return [edge for edge in graph.get("edges", []) if str(edge["out"]) in streams
            and (str(edge["in"]) in targets or str(edge.get("owner")) in owners)
            and edge["state"] in ("active", "paused")]


def app_track(title, app):
    return title.casefold() in {app.casefold(), f"app: {app}".casefold(), f"game: {app}".casefold()}


def session_clips(run):
    roots = list(dict.fromkeys([str(run.path / "home/Videos/Shadowless"),
                                 *records(run.evidence / "clip-roots.jsonl")]))
    files = {}
    for root in roots:
        path = Path(root).resolve()
        if path.is_relative_to(run.path) and path != run.path:
            files.update(inventory(path))
    return roots, files


def report_acceptance_clips(run, row, player, editor):
    roots, files = session_clips(run)
    baseline = json.loads(read(run.evidence / "baseline.clips.json") or "{}")
    new_files = files.keys() - baseline.keys()
    inspection = {}
    for i, path in enumerate(sorted(new_files), 1):
        details = inspect_clip(Path(path), run.evidence, f"clip-{i:03}")
        inspection[path] = details
        problems = details["problems"]
        row(Path(path).name, "FAIL" if problems else "PASS", "; ".join(problems) or "Full decode passed.",
            details["probe"], details["decode"], details.get("packets", ""))
    before, after = player.get("files", {}), editor.get("files", {})
    exports = {path for path in after.keys() - before.keys()
               if path in inspection and files[path] == after[path]}
    original_files_kept = bool(before) and all(after.get(path) == files.get(path) == info
                                               for path, info in before.items())
    dump(run.evidence / "clips.json", {"roots": roots, "inspected": inspection, "exports": sorted(exports)})
    row("Quick Editor export",
        "PASS" if len(exports) == 2 and original_files_kept
        and all(not inspection[path]["problems"] for path in exports) else "FAIL",
        f"{len(exports)} new export(s) since the player mark; pre-existing clips kept: {original_files_kept}.",
        "clips.json", "marks.jsonl")


def report_clips(run, row, marks, first, last):
    roots, files = session_clips(run)
    before = first("player").get("files", {})
    after = last("editor-export").get("files", {})
    exports = {path for path in after.keys() - before.keys()
               if path in files and files[path] == after[path]}
    baseline = run.evidence / "baseline.clips.json"
    existing = json.loads(read(baseline) or "{}")
    clips = {path: info for path, info in files.items() if path not in exports and path not in existing}
    saves = [mark for mark in marks if SAVE.fullmatch(mark["label"])]
    saved = marked_clip_paths(run, clips, saves)
    inspection = {}
    row("Replay started", "PASS" if first("replay-on").get("status", {}).get("replay_active") is True else "FAIL",
        "Core must report an active replay buffer at replay-on.", "marks.jsonl")
    valid_saves = bool(saves) and [int(SAVE.fullmatch(mark["label"])[1]) for mark in saves] == list(range(1, len(saves) + 1))
    row("Replay saves", "PASS" if valid_saves and len(saves) >= 3 and len(saves) == len(clips) else "FAIL",
        f"{len(saves)} marked saves, {len(clips)} new replay clips. Expect at least three numbered saves.",
        "clips.json", "marks.jsonl")
    for i, path in enumerate(sorted(files), 1):
        details = inspect_clip(Path(path), run.evidence, f"clip-{i:03}")
        inspection[path] = details
        problems = details["problems"]
        if path in clips and len(details["audio_titles"]) < 2:
            problems.append("expected separate system and microphone audio tracks")
        titles = ", ".join(title or "(untitled)" for title in details["audio_titles"])
        stats = (f"{details['duration'] or 'unknown'} s, {len(details['audio_titles'])} audio "
                 f"track(s) [{titles}], A/V delta {details.get('longest_audio_delta_s', 'unknown')} s")
        row(Path(path).name, "FAIL" if problems else "PASS", stats + (". " + "; ".join(problems) if problems else ""),
            details["probe"], details["decode"], details.get("packets", ""))
    dump(run.evidence / "clips.json", {"roots": roots, "saves": saved, "inspected": inspection,
                                      "exports": sorted(exports)})
    export_marked = bool(first("player") and last("editor-export"))
    row("P6 Quick Editor export",
        "PASS" if export_marked and exports and all(not inspection[p]["problems"] for p in exports) else "FAIL",
        f"{len(exports)} new file(s) since the player mark. Every export must decode.",
        "clips.json", "marks.jsonl")
    row("P6 Player", "MANUAL", "Owner checks playback, seek, volume and audio groups.", "marks.jsonl")
    return saved, inspection


def timed_line(line):
    stamp = TIMESTAMP.search(line)
    if stamp:
        return datetime.fromisoformat(stamp[0].replace("Z", "+00:00")).timestamp()
    return None


def report_mic(run, row, first, last, marks, saved, inspection, lines):
    mute, unmute = first("mic-mute"), last("mic-unmute")
    lo, hi = mute.get("t", 0), unmute.get("t", 0)
    matches = []
    uncertain = []
    for source, number, line in lines:
        if not source.name.startswith(("core.", "engine.")) or not OVERRUN.search(line):
            continue
        stamp = timed_line(line)
        if stamp is None:
            uncertain.append((source, number, line))
        elif lo <= stamp <= hi:
            matches.append((source, number, line))
    write_matches(run, "mic-overruns.log", matches + uncertain)
    after = [mark for mark in marks if SAVE.fullmatch(mark["label"]) and mark["t"] > hi]
    mic_ok = bool(after) and all("microphone" in {s.casefold() for s in
                   inspection.get(saved.get(mark["label"]), {}).get("audio_titles", [])} for mark in after)
    effective = [(mark.get("audio-effective", {}).get("effective") or {}) for mark in (mute, unmute)]
    mic_tested = (lo < hi and all(value.get("mic") is True for value in effective)
                  and [value.get("mic_mute") for value in effective] == [True, False]
                  and all(mark.get("status", {}).get("replay_active") is True for mark in (mute, unmute)))
    row("P1 Mic mute and unmute", "PASS" if mic_tested else "FAIL",
        "Expected a muted mic at the first mark and an unmuted mic at the second, with replay active at both.",
        "marks.jsonl")
    row("P1 Microphone after unmute", "PASS" if mic_tested and mic_ok else "FAIL",
        f"Checked named Microphone tracks in {len(after)} post-unmute save(s).", "clips.json", "marks.jsonl")

    journal_hits = []
    journal_ok = run.synthetic
    journal_evidence = run.evidence / "mic-pipewire.log"
    if not run.synthetic and lo < hi:
        args = ["journalctl", "--user", "-u", "pipewire-pulse.service", "--no-pager", "-o", "short-unix"]
        code, output, error = run_tool(args + ["--since", f"@{lo:.6f}", "--until", f"@{hi:.6f}"])
        check, recent, _ = run_tool(args + ["--until", f"@{hi:.6f}", "-n", "1"])
        journal_ok = not code and not check and bool(re.search(r"^\d+\.\d+ ", recent, re.M))
        journal_hits = [line for line in output.splitlines() if PULSE_OVERRUN.search(line)]
        journal_evidence.write_text("\n".join([f"Readable Pulse journal: {journal_ok}", *journal_hits, error]) + "\n")
    else:
        journal_evidence.write_text("Pulse journal collection is unavailable for this interval or synthetic run.\n")
    count = len(matches) + len(journal_hits)
    obscured = uncertain or not journal_ok or any("engine-log session cap reached" in line
                         or "engine-log suppressed" in line and "engine-diagnostic" in line for _, _, line in lines)
    result = "FAIL" if not mic_tested or count else "MANUAL" if obscured else "PASS"
    row("P1 Muted overruns", result, f"{count} timestamped overrun line(s) between marks."
        + (" Some overrun evidence was unavailable or could not be timed." if obscured else ""),
        "mic-overruns.log", "mic-pipewire.log", "marks.jsonl")


def report_app(run, row, first, last, marks, saved, inspection):
    join, leave = first("app-join"), last("app-leave")
    app = join.get("app") or leave.get("app")
    ordered = join.get("t", 0) < leave.get("t", 0)
    audio = [mark.get("audio-effective", {}) for mark in (join, leave)]
    plan = [{str(track.get("id", "")).casefold() for track in
             (value.get("effective") or {}).get("tracks") or [] if track.get("role") == "application"}
            for value in audio]
    pids = {str(pid) for mark in (join, leave) for pid in mark.get("engine_pids", [])}
    graphs = [mark.get("pipewire", {}) for mark in (join, leave)]
    graph_ok = all("error" not in graph and "edges" in graph for graph in graphs)
    routes = [route_names(graph, app, pids) if app else [] for graph in graphs]
    snapshots_ok = all(value.get("effective") and "error" not in value for value in audio)
    dynamic = (audio[0].get("effective") or {}).get("routing") == "dynamic"
    core_departure = bool(app and app.casefold() in plan[0] - plan[1])
    graph_departure = bool(routes[0] and not routes[1])
    detail = {"app": app, "core_configured_routes": [sorted(items) for items in plan],
              "pipewire_routes": routes, "engine_pids": sorted(pids)}
    dump(run.evidence / "app-routes.json", detail)
    consistent_name = not (join.get("app") and leave.get("app") and
                           join["app"].casefold() != leave["app"].casefold())
    route_result = "FAIL"
    if ordered and app and consistent_name and snapshots_ok and dynamic:
        if graph_departure or core_departure and not routes[1]:
            route_result = "PASS"
        elif not graph_ok:
            route_result = "MANUAL"
    row("P3 App joined and left", route_result,
        f"{app or 'No app named'} with {len(routes[0])} recorder link(s) at join and {len(routes[1])} at leave. "
        "Core can retain the registered stem after its live PipeWire links are gone.",
        "marks.jsonl", "app-routes.json")
    after_join = [mark for mark in marks if SAVE.fullmatch(mark["label"])
                  and join.get("t", 0) < mark["t"]]
    tracks_ok = app and ordered and after_join and all(any(app_track(title, app) for title in
                                  inspection.get(saved.get(mark["label"]), {}).get("audio_titles", []))
                                  for mark in after_join)
    row("P3 App track in replay", "PASS" if tracks_ok else "FAIL",
        f"Checked {len(after_join)} save(s) marked after the app joined.", "clips.json", "marks.jsonl")


def report_overlay(run, row, first, last, lines):
    # This Core has no attach/interactive log statements. Its per-client
    # overlay snapshot and subscribed control events provide the same state.
    attached = re.compile(r"overlay[ :]+feed attached|attached overlay feed", re.I)
    toggles = re.compile(r"interactive (?:on|off)\b")
    matches = [(source, num, line) for source, num, line in lines
               if source.name.startswith("core.") and (attached.search(line) or toggles.search(line))]
    write_matches(run, "overlay-core.log", matches)
    opening, closing = first("altz-open"), last("altz-close")
    open_frames = opening.get("overlay", {}).get("frames", [])
    close_frames = closing.get("overlay", {}).get("frames", [])
    states = [[frame.get("on") for frame in frames if frame.get("ev") == "interactive"]
              for frames in (open_frames, close_frames)]
    ordered = opening.get("t", 0) < closing.get("t", 0)
    logged_states = [
        any(re.search(rf"interactive {flag}\b", line)
            and (stamp := timed_line(line)) is not None
            and abs(stamp - mark.get("t", 0)) <= 10 for _, _, line in matches)
        for flag, mark in (("on", opening), ("off", closing))
    ]
    logged = any(attached.search(line) for _, _, line in matches) and all(logged_states)
    panic = [(source, num, line) for source, num, line in lines
             if source.name.startswith(("app.", "overlay.")) and re.search(r"\bpanic(?:ked)?\b", line, re.I)]
    write_matches(run, "overlay-panics.log", panic)
    control = [record for record in records(run.evidence / "core-events.jsonl")
               if record["line"].startswith("event interactive ")]
    dump(run.evidence / "overlay-transitions.json", control)
    overlay_ok = ordered and (logged or states == [[True], [False]]) and not panic
    row("P5 Core overlay feed and Alt+Z", "PASS" if overlay_ok else "FAIL",
        f"Overlay interactive snapshots: {states[0]} at open, {states[1]} at close. "
        f"{len(control)} control transition event(s), {len(panic)} app/overlay panic line(s).",
        "marks.jsonl", "overlay-transitions.json", "overlay-core.log", "overlay-panics.log")
    row("P5 Overlay visuals", "MANUAL", "Owner checks focus, fullscreen, picker, indicator and save toasts.", "marks.jsonl")


def report_cleanup(run, row):
    filename = "cleanup.json"
    evidence = run.evidence / filename
    if not evidence.exists():
        dump(run.evidence / "cleanup-missing.json", {"error": "Run stop to collect cleanup evidence."})
        row("Cleanup", "FAIL", "Run stop to collect cleanup evidence.", "cleanup-missing.json")
        return
    cleanup = json.loads(read(evidence))
    graceful, remaining = cleanup["graceful"], cleanup["remaining"]
    clean = ((graceful["quit_attempted"] or graceful.get("owner_quit"))
             and not any(graceful[name] for name in ("processes", "mounts", "sockets"))
             and not cleanup.get("scope_before_kill"))
    final = not any(remaining.values()) and cleanup["sampler_stopped"]
    row("Cleanup processes, sockets and AppImage mount", "PASS" if clean and final else "FAIL",
        f"AppImage quit: {graceful['quit']}. {len(graceful['processes'])} process(es) at the deadline, "
        f"{len(cleanup['escalations'])} escalation(s), {len(remaining['processes'])} process(es) remaining, "
        f"{len(cleanup.get('scope_before_kill', []))} process(es) still in the run scope after the quit.",
        filename, "cleanup.diff", "stop.processes.json")
    before, after = cleanup["shell_before"], cleanup["shell_after"]
    row("P2 Desktop shell PID", "FAIL" if before is None or before != after else "PASS" if before else "MANUAL",
        f"Before: {[p['pid'] for p in before or []]}. After: {[p['pid'] for p in after]}. "
        + ("" if before else "No dms, quickshell or qs identified in the baseline."),
        "baseline.desktop.json", "stop.desktop.json")
    before, after = cleanup["pipewire_before"] or {}, cleanup["pipewire_after"]
    valid = all(key in graph for key in ("nodes", "links") for graph in (before, after))
    counts = (f"Nodes {before.get('nodes')} → {after.get('nodes')}, "
              f"links {before.get('links')} → {after.get('links')}.")
    row("Cleanup PipeWire", "MANUAL" if not valid else "PASS" if all(
        before[key] == after[key] for key in ("nodes", "links")) else "FAIL",
        counts, "baseline.pipewire.json", "stop.pipewire.json")
    row("Cleanup directory diff", "PASS" if not remaining["gsr_tmp"] else "FAIL",
        f"{len(remaining['gsr_tmp'])} new Shadowless GSR directories in /tmp. "
        "The diff includes other desktop activity and the production launcher lock.",
        "cleanup.diff", filename)


def report_input(run, row, first, last):
    baseline = json.loads(read(run.evidence / "baseline.input.json") or "{}")
    grant_mark, revoke_mark = first("input-grant"), last("input-revoke")
    grant, revoke = grant_mark.get("input", {}), revoke_mark.get("input", {})
    granted = baseline.get("rule_present") is False and grant.get("rule_present") is True
    ordered = grant_mark.get("t", 0) < revoke_mark.get("t", 0)
    row("Input rule after grant", "PASS" if granted else "FAIL",
        f"{RULE} present after grant, absent before the test.", "marks.jsonl", "baseline.input.json")
    row("Input rule after revoke", "PASS" if ordered and revoke.get("rule_present") is False else "FAIL",
        "The rule was absent after the revoke mark.", "marks.jsonl")
    same_core = grant.get("pid") == revoke.get("pid") and grant.get("start_ticks") == revoke.get("start_ticks")
    row("Core input descriptors after revoke",
        "PASS" if ordered and same_core and revoke.get("input_fds") == [] else "FAIL",
        f"Core PID {revoke.get('pid', 'unavailable')}, input FDs after grant: "
        f"{grant.get('input_fds', 'unavailable')}, after revoke: {revoke.get('input_fds', 'unavailable')}.",
        "marks.jsonl")
    # Restoration of the original system state, checked at stop (not only at the revoke mark).
    cleanup = json.loads(read(run.evidence / "cleanup.json") or "{}")
    final = cleanup.get("input_final")
    restored = (final is not None and final.get("rule_present") is False and final.get("pending_present") is False
                and baseline.get("pending_present") is False and final.get("acl") == baseline.get("acl"))
    row("Input system state restored at stop", "PASS" if restored else "FAIL",
        f"Rule present: {final and final.get('rule_present')}, pending cleanup: {final and final.get('pending_present')}, "
        f"input-device ACL entries now {len((final or {}).get('acl', []))} vs {len(baseline.get('acl', []))} before "
        "(must be identical).", "cleanup.json", "baseline.input.json")
    if not (run.path / "input-only").exists():
        return
    engines = [p for sample in records(run.evidence / "samples.jsonl") for p in sample.get("processes", [])
               if p.get("comm", "").startswith("gpu-screen-reco")]
    row("No capture during the input-only session", "PASS" if not engines else "FAIL",
        f"{len(engines)} recorder sample(s) seen; session B must never start the recorder.", "samples.jsonl")


def verify(run):
    rows = []
    results = []

    def row(name, result, detail, *files):
        paths = [run.evidence / file for file in files if (run.evidence / file).is_file()]
        links = " · ".join(f"[{path.name}]({os.path.relpath(path, run.path)})" for path in paths)
        clean = lambda value: str(value).replace("|", "\\|").replace("\n", " ")
        rows.append(f"| {clean(name)} | {result} | {clean(detail)} | {links} |")
        results.append(result)

    marks_path = run.evidence / "marks.jsonl"
    marks_path.touch(exist_ok=True)
    marks = records(marks_path)

    def first(label):
        return next((mark for mark in marks if mark["label"] == label), {})

    def last(label):
        return next((mark for mark in reversed(marks) if mark["label"] == label), {})

    lines = production_lines(run)
    launch = json.loads(read(run.evidence / "launch.json") or "{}")
    image = json.loads(read(run.evidence / "appimage.json") or "{}")
    row("Production AppImage launch", "PASS" if launch.get("core_ready") else "FAIL",
        f"{image.get('source_name', 'AppImage')} — background exit: {launch.get('background_exit', 'unavailable')}.",
        "appimage.json", "launch.json", "../logs/background.log")
    legacy = run.path / "config/Shadowless/Shadowless.conf"
    if legacy.is_file():
        migration = legacy.with_name("legacy-0.3-migration.json")
        try:
            manifest = json.loads(read(migration))
        except ValueError:
            manifest = {}
        finished = manifest.get("version") == 1 and manifest.get("source") == str(legacy)
        applied = manifest.get("applied", [])
        dump(run.evidence / "migration.json", manifest)
        row("0.3 settings migration", "PASS" if finished else "FAIL",
            f"{len(applied)} migrated setting(s). The run's recordings folder was preconfigured.",
            "migration.json", "process-errors.log")
    input_only = (run.path / "input-only").exists()
    if run.acceptance_040:
        report_acceptance_clips(run, row, first("player"), last("editor"))
    elif not input_only:
        saved, inspection = report_clips(run, row, marks, first, last)
        rejections = [(source, number, line) for source, number, line in lines
                      if source.name.startswith("core.") and REJECTION in line]
        write_matches(run, "replay-rejections.log", rejections)
        core_log = run.logs / "core.log"
        can_check = core_log.is_file() and any(SAVE.fullmatch(mark["label"]) for mark in marks)
        row("P4 Replay incomplete rejection", "PASS" if can_check and not rejections else "FAIL",
            f"{len(rejections)} matching Core log line(s).", "replay-rejections.log", "marks.jsonl")
        report_mic(run, row, first, last, marks, saved, inspection, lines)
        report_app(run, row, first, last, marks, saved, inspection)
        report_overlay(run, row, first, last, lines)
    if input_only or first("input-grant") or first("input-revoke"):
        report_input(run, row, first, last)
    errors = [(source, number, line) for source, number, line in lines
              if source.name.startswith(("core.", "app.", "overlay.")) and LOG_ERROR.search(line)]
    write_matches(run, "process-errors.log", errors)
    missing = [name for name in ("core.log", "app.log") if not (run.logs / name).is_file()]
    row("Core, app and overlay errors", "FAIL" if errors or missing else "PASS",
        f"{len(errors)} panic/ERROR line(s)." + (f" Missing logs: {', '.join(missing)}." if missing else ""),
        "process-errors.log")
    samples = records(run.evidence / "samples.jsonl")
    peaks = Counter()
    for sample_row in samples:
        for proc in sample_row["processes"]:
            name = f"{Path(proc['exe']).name} (PID {proc['pid']}, start {proc['start_ticks']})"
            peaks[name] = max(peaks[name], proc["rss_kib"])
    dump(run.evidence / "resources.json", peaks)
    exceeded = max(peaks.values(), default=0) > 2048 * 1024
    detail = ", ".join(f"{name}: {rss / 1024:.1f} MiB" for name, rss in sorted(peaks.items()))
    row("Peak process RSS", "FAIL" if exceeded else "PASS" if peaks else "MANUAL",
        detail or "No process samples collected.", "resources.json", "samples.jsonl")
    report_cleanup(run, row)
    report = run.path / "REPORT.md"
    header = "SYNTHETIC (fixture run)" if run.synthetic else "PHYSICAL (owner-run)"
    session = "B (input permissions)" if input_only else "A (production capture)"
    version = "0.4.0" if run.acceptance_040 else "RC9"
    report.write_text(f"# Shadowless {version} physical test — {header}\n\nSession {session}\n\n"
                      "| Check | Result | Observation | Evidence |\n| --- | --- | --- | --- |\n"
                      + "\n".join(rows) + "\n")
    print(report)
    return int("FAIL" in results)


def require_archive_idle(run):
    if run.scope_pids() or mounts(run):
        raise SessionError("A run process is still running or mounted. Stop the run first.")
    # Also catch the detached sampler and host tools, whose executable need not be in the AppImage.
    tag = os.fsencode(f"{TAG}={run.path}")
    for item in processes():
        if item["pid"] == os.getpid():
            continue
        proc = Path("/proc") / str(item["pid"])
        try:
            if proc.stat().st_uid != os.getuid():
                continue
            if item["exe"] and Path(item["exe"]).is_relative_to(run.path):
                raise SessionError(f"Run process {item['pid']} is still running. Stop the run first.")
            if (tag in (proc / "environ").read_bytes().split(b"\0")
                    or Path(os.readlink(proc / "cwd")).is_relative_to(run.path)):
                raise SessionError(f"Run process {item['pid']} is still running. Stop the run first.")
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
    for line in Path("/proc/self/mountinfo").read_text().splitlines():
        mount = re.sub(r"\\([0-7]{3})", lambda match: chr(int(match[1], 8)), line.split()[4])
        if Path(mount).is_relative_to(run.path):
            raise SessionError(f"A filesystem is mounted inside the run: {mount}")


def finish_archive(run, owner_home, args):
    if not CURRENT.is_symlink() or run.path.parent != RUNS or CURRENT.resolve() != run.path:
        raise SessionError("Refusing a run path outside the runs directory.")
    require_archive_idle(run)
    root = owner_home / ".local/share/dev-artifacts/shadowless/physical-acceptance"
    dest = root / args.dest
    if root.resolve() != root or not dest.resolve().is_relative_to(root) or dest.resolve() == root:
        raise SessionError("Archive destination is outside physical-acceptance.")
    dest = dest.resolve()
    if dest.is_relative_to(RUNS):
        raise SessionError("Archive destination must be outside the runs directory.")
    if os.path.lexists(dest):
        raise SessionError(f"Archive destination already exists: {dest}")

    roots = [run.path / "home/Videos/Shadowless",
             *map(Path, records(run.evidence / "clip-roots.jsonl"))]
    for path in roots:
        if (not path.is_absolute() or path.resolve() == run.path
                or not path.resolve().is_relative_to(run.path)):
            raise SessionError(f"Recording folder is outside the run: {path}")
    roots, files = session_clips(run)

    def copy_file(source, target):
        if source.is_symlink() or not source.is_file():
            raise SessionError(f"Expected a regular archive source file: {source}")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)
        with source.open("rb") as original, target.open("rb") as copied:
            if hashlib.file_digest(original, "sha256").digest() != hashlib.file_digest(copied, "sha256").digest():
                raise SessionError(f"Archive checksum mismatch: {source}")

    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".physical-archive-", dir=dest.parent) as temp:
        staged = Path(temp) / "archive"
        staged.mkdir()
        (staged / "evidence").mkdir()
        for source in sorted(run.evidence.rglob("*")):
            target = staged / source.relative_to(run.path)
            if source.is_dir() and not source.is_symlink():
                target.mkdir(exist_ok=True)
            elif args.with_clips or source.suffix.lower() not in {".mp4", ".mkv", ".webm"}:
                copy_file(source, target)
        for source in [run.path / "REPORT.md", *sorted(run.path.glob("RESULTS*"))]:
            if os.path.lexists(source):
                copy_file(source, staged / source.name)
        dump(staged / "clip-manifest.json", {"roots": roots, "files": {
            name: {"size": info[2], "mtime_ns": info[3]} for name, info in files.items()}})
        if args.with_clips:
            for name in files:
                source = Path(name)
                copy_file(source, staged / "clips" / source.relative_to(run.path))
        # Reserve the destination exclusively before publishing the verified directory.
        dest.mkdir()
        staged.rename(dest)
    require_archive_idle(run)
    if not CURRENT.is_symlink() or CURRENT.resolve() != run.path:
        raise SessionError("runs/current changed during archive. The run was kept.")
    shutil.rmtree(run.path)
    CURRENT.unlink()
    print(dest)


def main():
    parser = argparse.ArgumentParser(prog="session.sh")
    commands = parser.add_subparsers(dest="command", required=True)
    prepare_parser = commands.add_parser("prepare", help="copy the AppImage into a fresh private run")
    prepare_parser.add_argument("appimage")
    prepare_parser.add_argument("--legacy-config")
    prepare_parser.add_argument("--acceptance-040", action="store_true", help="use the 0.4.0 owner acceptance marks")
    prepare_parser.add_argument("--synthetic", action="store_true", help="label a fake-AppImage run synthetic")
    start_parser = commands.add_parser("start", help="launch the prepared AppImage")
    start_parser.add_argument("--input-only", action="store_true")
    mark_parser = commands.add_parser("mark", help="save evidence after an owner action")
    mark_parser.add_argument("label")
    mark_parser.add_argument("app_name", nargs="?")
    req_parser = commands.add_parser("req", help="send a Core request to this run")
    req_parser.add_argument("request", nargs="+")
    for name in ("stop", "verify"):
        commands.add_parser(name)
    archive_parser = commands.add_parser("finish-archive", help="archive evidence and remove the stopped run")
    archive_parser.add_argument("dest", type=Path, help="path under the owner's physical-acceptance directory")
    archive_parser.add_argument("--with-clips", action="store_true")
    # The detached sampler keeps the run path it was created for.
    args = parser.parse_args(sys.argv[2:]) if sys.argv[2:3] != ["_sample"] else None
    runtime = runtime_dir()
    if args is None:
        run = Run(Path(sys.argv[3]), runtime)
        run.isolate()
        sample(run)
        return 0
    if RUNS.is_symlink():
        raise SessionError("Refusing a symlinked runs directory.")
    if args.command == "prepare":
        RUNS.mkdir(mode=0o700, exist_ok=True)
    if not private_dir(RUNS):
        raise SessionError("Use ./session.sh prepare APPIMAGE first.")
    with (RUNS / ".lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if args.command == "prepare":
            prepare(args, runtime)
            return 0
        owner_home = Path(os.environ.get("HOME", ""))
        if args.command == "finish-archive" and not owner_home.is_absolute():
            raise SessionError("Set HOME to the owner's absolute home directory.")
        run = load_run(runtime)
        if args.command == "start":
            start(run, args)
        elif args.command == "mark":
            mark(run, args.label, args.app_name)
        elif args.command == "req":
            code, reply, error = run.req(" ".join(args.request), 15)
            if reply:
                print(reply)
            if error:
                print(error, file=sys.stderr)
            return code
        elif args.command == "stop":
            stop_all(run)
        elif args.command == "verify":
            return verify(run)
        elif args.command == "finish-archive":
            finish_archive(run, owner_home.resolve(), args)
    return 0


try:
    os.umask(0o077)
    sys.exit(main())
except (SessionError, OSError, ValueError) as error:
    print(f"session.sh: {error}", file=sys.stderr)
    sys.exit(1)
PY
