"""Socket double for tests in a sandbox that blocks AF_UNIX bind/connect."""
import errno
import io
import json
import os
from pathlib import Path
import struct


class FixtureSocket:
    def __init__(self, *args):
        self.path = None

    def __enter__(self):
        return self

    def __exit__(self, *ignored):
        pass

    def settimeout(self, seconds):
        pass

    def connect(self, path):
        self.path = Path(path)
        self.pid = int(self.path.read_text())

    def getsockopt(self, *args):
        return struct.pack("3i", self.pid, os.getuid(), os.getgid())

    def sendall(self, data):
        # Snapshot and status checks still work. There is no subscription
        # stream in this unit-level transport double.
        raise OSError(errno.ENOTSUP, "fixture subscription unavailable")

    def makefile(self):
        state = json.loads(Path("fixture-state.json").read_text())
        frames = ({"ev": "replay", "on": True}, {"ev": "recording", "on": False},
                  {"ev": "interactive", "on": state["interactive"]}, {"ev": "toast-off"})
        return io.StringIO("".join(json.dumps(frame) + "\n" for frame in frames))
