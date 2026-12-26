"""Socket and worker fixture. The copied executables belong to the private AppDir."""
import json
import os
from pathlib import Path
import signal
import socket
import sys
import threading
import time
from urllib.parse import quote


RUN = Path(os.environ["HOME"]).parent
EXTRACTED = RUN / "tmp/appimage_extracted_fixture"
CLIPS = RUN / "home/Videos/Shadowless"
LOGS = RUN / "state/Shadowless/logs"
STATE = RUN / "fixture-state.json"


def write(path, data):
    temp = path.with_suffix(".next")
    temp.write_text(json.dumps(data))
    temp.replace(path)


def state():
    return json.loads(STATE.read_text())


def fixture_req():
    if os.environ.get("FIXTURE_TRANSPORT") == "files":
        control = Path(sys.argv[1])
        command = sys.argv[2]
        if command == "quit":
            stop_workers()
            control.with_suffix(".quit").touch()
            print("bye")
        else:
            print(reply_to(command))
        return
    with socket.socket(socket.AF_UNIX) as client:
        client.connect(sys.argv[1])
        client.sendall((sys.argv[2] + "\n").encode())
        with client.makefile() as stream:
            print(stream.readline().rstrip())


def worker():
    name = Path(os.readlink("/proc/self/exe")).name
    (RUN / f"{name}.pid").write_text(str(os.getpid()))
    while True:
        signal.pause()


def stop_workers():
    for name in ("shadowless-app", "shadowless-overlay", "gpu-screen-recorder"):
        if name == "shadowless-overlay" and (RUN / "leave-overlay").exists():
            continue
        try:
            pid = int((RUN / f"{name}.pid").read_text())
            # Only the named binary copied for this test.
            if Path(os.readlink(f"/proc/{pid}/exe")).is_relative_to(EXTRACTED):
                os.kill(pid, signal.SIGTERM)
        except (FileNotFoundError, ProcessLookupError):
            continue


def reply_to(command):
    if command == "status":
        return "err unknown command"
    if command == "capture-state":
        return 'capture-state {"replay_active": true, "recording_active": false, "paused": false}'
    if command == "audio-effective":
        # Core's registered stem persists even when the live route leaves.
        tracks = [{"role": "application", "id": "Firefox"}]
        return "audio-effective " + json.dumps({"effective": {
            "routing": "dynamic", "mic": True, "mic_mute": state()["muted"], "tracks": tracks,
        }})
    if command == "clips-dir":
        return "clips-dir " + quote(str(CLIPS), safe="")
    return "ok"


def server(control_path):
    shutdown = threading.Event()
    subscribers = set()
    write(STATE, {"app": False, "interactive": False, "muted": False})
    for name in ("core", "app", "overlay"):
        (LOGS / f"{name}.log").touch()
    if os.environ.get("FIXTURE_TRANSPORT") == "files":
        # An in-process peer double reads these files when the test sandbox
        # forbids Unix socket bind/connect. No production command sees them.
        control = Path(control_path)
        feed = control.with_suffix(".sock.overlay")
        trigger = control.with_suffix(".quit")
        for path in (control, feed):
            path.write_text(str(os.getpid()))
        while not trigger.exists():
            time.sleep(0.025)
        for path in (control, feed, trigger):
            path.unlink()
        return
    endpoints = [socket.socket(socket.AF_UNIX) for _ in range(2)]
    for endpoint, path in zip(endpoints, (control_path, control_path + ".overlay")):
        endpoint.bind(path)
        endpoint.listen()
        endpoint.settimeout(0.1)

    def serve_client(client, overlay):
        with client:
            if overlay:
                flags = [{"ev": "replay", "on": True}, {"ev": "recording", "on": False},
                         {"ev": "interactive", "on": state()["interactive"]}, {"ev": "toast-off"}]
                client.sendall("".join(json.dumps(frame) + "\n" for frame in flags).encode())
                return
            with client.makefile() as stream:
                command = stream.readline().strip()
            if not command:
                return
            if command == "subscribe":
                client.sendall(b"ok\n")
                subscribers.add(client)
                shutdown.wait()
                subscribers.discard(client)
                return
            reply = reply_to(command)
            if command == "quit":
                stop_workers()
                for endpoint in (control_path, control_path + ".overlay"):
                    Path(endpoint).unlink()
                reply = "bye"
            try:
                client.sendall((reply + "\n").encode())
            except BrokenPipeError:
                return  # Listening-socket ownership probes never send a request.
            if command == "quit":
                shutdown.set()

    def listen(endpoint, overlay):
        with endpoint:
            while not shutdown.is_set():
                try:
                    client, _ = endpoint.accept()
                except socket.timeout:
                    continue
                threading.Thread(target=serve_client, args=(client, overlay), daemon=True).start()

    threads = [threading.Thread(target=listen, args=(endpoint, bool(i)))
               for i, endpoint in enumerate(endpoints)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


# The copied shadowless-core is Python itself, so "req" is a Python entry
# script in AppDir/bin only for the fixture. The shell image sets it up.
if sys.argv[1] == "server":
    server(sys.argv[2])
elif sys.argv[1] == "worker":
    worker()
else:
    fixture_req()
