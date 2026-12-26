# Synthetic Core for the overlay: serves SOCK, answers hello with config, forwards each line of FIFO verbatim.
import os, socket, sys, threading, json
sock, fifo = sys.argv[1], sys.argv[2]
if os.path.exists(sock): os.unlink(sock)
srv = socket.socket(socket.AF_UNIX); srv.bind(sock); srv.listen(1)
cfg = json.dumps(dict(ev="config", indicator=True, ipos="top-right", nstyle="tile", nsize="compact", npos="top-right", nms=3200, sound=False, icon="violet", buffer=30, limit=0, paused=False), separators=(",", ":"))
c, _ = srv.accept()
def reader():
    for l in c.makefile():
        if '"ev":"hello"' in l: c.sendall((cfg + "\n").encode())
threading.Thread(target=reader, daemon=True).start()
while True:
    with open(fifo) as f:
        for line in f:
            line = line.strip()
            if line: c.sendall((line + "\n").encode()); print("sent", line, flush=True)
