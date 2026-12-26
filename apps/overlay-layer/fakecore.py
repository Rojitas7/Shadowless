#!/usr/bin/env python3
"""Fake Core for the overlay: serves the v2 overlay protocol on a Unix socket, plays a scripted sequence, prints what the overlay sends.
usage: fakecore.py SOCKET [script]   scripts: demo (default), toasts, menu, idle, reconnect"""
import os, socket, sys, threading, time, json
path = sys.argv[1]; script = sys.argv[2] if len(sys.argv) > 2 else "demo"
if os.path.exists(path): os.unlink(path)
srv = socket.socket(socket.AF_UNIX); srv.bind(path); os.chmod(path, 0o600); srv.listen(2)
import os as _o
cfg = dict(ev="config", indicator=True, ipos="top-right", nstyle=_o.environ.get("NSTYLE","tile"), nsize=_o.environ.get("NSIZE","compact"), npos=_o.environ.get("NPOS","top-right"), nms=int(_o.environ.get("NMS","3200")), sound=True, icon="violet", buffer=30, limit=0, paused=False)
def serve():
    c, _ = srv.accept(); print("overlay connected", flush=True)
    def send(o, wait=0.0):
        s = o if isinstance(o, str) else json.dumps(o, separators=(",", ":"))
        c.sendall((s + "\n").encode()); print("sent", s, flush=True); time.sleep(wait)
    def reader():
        for l in c.makefile():
            print("FROM_OVERLAY", l.strip(), flush=True)
            if '"ev":"hello"' in l: send(cfg)
            if '"gallery-request"' in l: send({"ev": "gallery", "total": 3, "items": [["Valorant_2026-12-08.mp4", 31457280, 1], ["Recording_21-14.mp4", 104857600, 1], ["clip \"quoted\".mp4", 2097152, 1]]})
    threading.Thread(target=reader, daemon=True).start()
    time.sleep(0.6)
    send({"ev": "replay", "on": True}, 1.5)
    if script == "idle": time.sleep(40); return
    if script == "stack":
        for k, t, d in [("replay-on", "Instant Replay on", "Buffer of 30 s"), ("pause", "Recording paused", ""), ("device", "Audio device unavailable", "Microphone disconnected"), ("saved", "Clip saved", "Valorant_2026-12-08.mp4")]:
            send({"ev": "toast", "kind": k, "title": t, "detail": d}, 0.15)
        time.sleep(float(os.environ.get("HOLD", "30"))); return
    if script in ("demo", "toasts"):
        for k, t, d in [("replay-on", "Instant Replay on", "Buffer of 30 s"), ("rec-on", "Recording started", ""), ("pause", "Recording paused", ""), ("device", "Audio device unavailable", "Microphone disconnected"), ("error", "Capture error", "The capture engine stopped (code 1)")]:
            send({"ev": "toast", "kind": k, "title": t, "detail": d}, 1.2)
        send({"ev": "saving"}, 0.9)
        send({"ev": "clip-saved", "text": "Clip saved"}, 0.1)
        send({"ev": "toast", "kind": "saved", "title": "Clip saved", "detail": "Valorant_2026-12-08.mp4"}, 4.5)
    if script in ("demo", "menu"):
        send({"ev": "interactive", "on": True}, 12 if script == "demo" else 600)
        send({"ev": "interactive", "on": False}, 2)
    if script == "reconnect":
        time.sleep(3); c.shutdown(socket.SHUT_RDWR); c.close(); return
    send({"ev": "quit"}, 0.5)
threading.Thread(target=serve, daemon=True).start()
if script == "reconnect":
    time.sleep(5); print("second accept"); c2, _ = srv.accept(); print("overlay reconnected", flush=True); time.sleep(3)
else:
    while threading.active_count() > 1: time.sleep(0.5)
