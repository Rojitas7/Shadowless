#!/usr/bin/env python3
"""Print the first overlay-feed lines (replay/recording/interactive snapshot) of a running Core. Read-only."""
import socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(2); s.connect(sys.argv[1] + ".overlay")
buf = b""
try:
    while buf.count(b"\n") < 4:
        d = s.recv(4096)
        if not d: break
        buf += d
except socket.timeout:
    pass
print(buf.decode().strip())
