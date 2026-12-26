"""Check the engine's terminal evidence for a rejected replay."""
import argparse
import json
from pathlib import Path

PREFIX = "shadowless-engine-contract: shadowless-audio-replay-finalized: "


def omitted_route(log, app):
    for line in log.splitlines():
        if PREFIX not in line:
            continue
        try:
            event = json.loads(line.split(PREFIX, 1)[1])
        except json.JSONDecodeError:
            continue
        if event.get("success") is False and any(
            item.get("title") == app and item.get("reason") == "route-unavailable"
            for item in event.get("omitted", [])
        ):
            return True
    return False


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine_stderr", type=Path)
    parser.add_argument("application")
    args = parser.parse_args()
    print(json.dumps({"route_omission_evidence":
                      omitted_route(args.engine_stderr.read_text(errors="replace"), args.application)}))
