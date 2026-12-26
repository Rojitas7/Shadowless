#!/usr/bin/env bash
# rc-verify: one bounded, synthetic check of a built Linux AppImage before an owner session.
# Reuses agent-gui (private headless sway) and tools/dev/e2e-capture; it never touches the real session, the real
# HOME, real audio or input, and never captures anything personal. Physical checks stay in tools/dev/physical-test.
#
#   tools/dev/rc-verify/rc-verify.sh APPIMAGE OUT_DIR [--capture]
#
# Stages (each prints PASS/FAIL lines; exit 0 only if every selected stage passes):
#   package    checksum, payload, forbidden files, stripping, library resolution, absolute NEEDED, version label
#   lifecycle  cold --show shows the dashboard, repeated verbs keep one instance, --quit leaves no process or socket
#   migration  a fresh profile seeded with the 0.3 fixture migrates; the 0.3 file stays byte-identical
#   capture    (--capture, needs the NVIDIA lab of e2e-capture) replay saves, audio tracks and mute on the AppImage's
#              own Core/app/engine: e2e-capture scenarios 12,13 (0.4.0: device Dual + capture overlays)
set -uo pipefail
HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); REPO=$(cd -- "$HERE/../../.." && pwd)
[[ $# -ge 2 ]] || { sed -n 2,15p "$0"; exit 2; }
IMG=$(realpath -e -- "$1") || exit 2; OUT=$2; CAPTURE=0; [[ ${3:-} == --capture ]] && CAPTURE=1
[[ ! -e $OUT ]] || { echo "OUT_DIR must not exist: $OUT" >&2; exit 2; }
mkdir -p "$OUT" && OUT=$(realpath "$OUT"); FAIL=0
pass() { echo "PASS $*" | tee -a "$OUT/RESULTS.txt"; }
fail() { echo "FAIL $*" | tee -a "$OUT/RESULTS.txt"; FAIL=1; }
check() { local name=$1; shift; if "$@" >>"$OUT/detail.log" 2>&1; then pass "$name"; else fail "$name"; fi; }

# ---- package ---------------------------------------------------------------------------------------------------
(cd "$(dirname "$IMG")" && sha256sum -c --ignore-missing SHA256SUMS.txt) >>"$OUT/detail.log" 2>&1 && pass "package checksum" || fail "package checksum"
(cd "$OUT" && "$IMG" --appimage-extract >/dev/null) || { fail "package extract"; exit 1; }
R=$OUT/squashfs-root
check "package contents" python3 -I - "$R" <<'EOF'
import os, re, subprocess, sys
root = sys.argv[1]
need = ["AppRun", "usr/bin/shadowless-core", "usr/bin/shadowless-app", "usr/bin/shadowless-overlay",
        "usr/bin/game-catalog.json", "usr/engine/gpu-screen-recorder",
        "usr/share/doc/shadowless/engine/gsr-source.tar.gz", "usr/lib/libmpv.so.2"]
bad = [p for p in need if not os.path.exists(os.path.join(root, p))]
files = [os.path.join(d, f) for d, _, fs in os.walk(root) for f in fs]
# 0.4 is portal-only (no KMS helper), Qt-free, and ships symbols outside the AppImage.
bad += [f for f in files if re.search(r"gsr-kms-server|/libQt6|\.debug$", f)]
for f in files:
    if os.path.islink(f) or open(f, "rb").read(4) != b"\x7fELF":
        continue
    dyn = subprocess.run(["readelf", "-d", f], capture_output=True, text=True).stdout
    bad += [f"{f}: absolute NEEDED {n}" for n in re.findall(r"NEEDED.*\[(/[^\]]+)\]", dyn)]
    if "/usr/bin/" in f and "not stripped" in subprocess.run(["file", "-b", f], capture_output=True, text=True).stdout:
        bad.append(f"{f}: not stripped")
    env = dict(os.environ, LD_LIBRARY_PATH=os.path.join(root, "usr/lib"))
    missing = [l for l in subprocess.run(["ldd", f], capture_output=True, text=True, env=env).stdout.splitlines() if "not found" in l]
    bad += [f"{f}: {l.strip()}" for l in missing]
app = open(os.path.join(root, "usr/bin/shadowless-app"), "rb").read()
label = re.search(rb"v\d+\.\d+\.\d+ \xc2\xb7 [0-9a-f]{7,}\+?", app)
if not label or label.group().endswith(b"+"):
    bad.append(f"version label missing or dirty: {label and label.group()}")
print("label:", label and label.group().decode())
print("\n".join(bad) or "ok")
sys.exit(1 if bad else 0)
EOF
{ echo "compressed $(stat -c%s "$IMG")"; echo "unpacked $(du -sb --apparent-size "$R" | cut -f1)";
  find "$R" -type f -printf '%s %P\n' | sort -rn | head -15; } >"$OUT/size.txt"

# ---- lifecycle and migration in the private agent-gui session ------------------------------------------------------
agent-gui status 2>/dev/null | grep -q running || agent-gui start >/dev/null
SESSION=$(agent-gui status | sed -n 's/^session=\([a-z0-9]*\).*/\1/p'); XR=/run/user/$UID/agent-gui/$SESSION/xdg
[[ -d $XR ]] || { fail "agent-gui private runtime $XR"; exit 1; }
procs() { ps -eo comm=,args= | awk -v r="$R/usr/" 'index($0, r) && $1 ~ /^shadowless-/ {print $1}' | sort | uniq -c; }
profile() { # $1 = profile dir; prints env assignments for a fresh, private profile
    echo "HOME=$1 XDG_CONFIG_HOME=$1/.config XDG_STATE_HOME=$1/.local/state XDG_DATA_HOME=$1/.local/share XDG_CACHE_HOME=$1/.cache"; }
quit_and_check() { # $1 = profile dir, $2 = stage name
    env $(profile "$1") XDG_RUNTIME_DIR="$XR" "$R/usr/bin/shadowless-core" launch --quit >>"$OUT/detail.log" 2>&1
    for _ in $(seq 20); do [[ -z $(procs) ]] && break; sleep 0.5; done
    [[ -z $(procs) ]] && pass "$2: --quit leaves no process" || { fail "$2: --quit leaves no process"; procs >>"$OUT/detail.log"; }
    ls "$XR/Shadowless"/*.sock "$XR/Shadowless"/*.overlay >/dev/null 2>&1 && fail "$2: sockets removed" || pass "$2: sockets removed"
}
[[ -z $(procs) ]] || { fail "lifecycle: another instance of this bundle is running"; exit 1; }
P=$OUT/profile-cold; mkdir -p "$P"
agent-gui run -n rcv-life -t 300 -- sh -c "env $(profile "$P") '$R/AppRun' --show; env $(profile "$P") '$R/AppRun' --show; env $(profile "$P") '$R/AppRun' --toggle; env $(profile "$P") '$R/AppRun' --show; sleep 280" >/dev/null 2>&1
sleep 8
shot=$(agent-gui screenshot --force --max 400 2>/dev/null | tail -1 | cut -d' ' -f1); cp -- "$shot" "$OUT/cold-show.png" 2>/dev/null
mean=$(magick "$OUT/cold-show.png" -format '%[fx:mean]' info: 2>/dev/null || echo 0)
awk -v m="$mean" 'BEGIN{exit !(m > 0.02)}' && pass "lifecycle: cold --show shows the dashboard (mean $mean)" || fail "lifecycle: cold --show shows the dashboard (mean $mean)"
[[ $(procs | awk '{print $1}' | sort -u) == 1 && $(procs | wc -l) == 3 ]] && pass "lifecycle: one Core, app and overlay after repeated verbs" || { fail "lifecycle: one Core, app and overlay after repeated verbs"; procs >>"$OUT/detail.log"; }
quit_and_check "$P" lifecycle
agent-gui close rcv-life >/dev/null 2>&1

P=$OUT/profile-migration; mkdir -p "$P/.config/Shadowless" "$P/Clips"
sed "s|@CLIPS@|$P/Clips|" "$REPO/crates/core/src/legacy_migration_fixture.conf" >"$P/.config/Shadowless/Shadowless.conf"
before=$(sha256sum <"$P/.config/Shadowless/Shadowless.conf")
agent-gui run -n rcv-migr -t 120 -- sh -c "env $(profile "$P") '$R/AppRun' --background; sleep 100" >/dev/null 2>&1
for _ in $(seq 30); do [[ -f $P/.config/Shadowless/legacy-0.3-migration.json ]] && break; sleep 0.5; done
check "migration: record written" test -f "$P/.config/Shadowless/legacy-0.3-migration.json"
check "migration: 0.4 settings written" test -s "$P/.config/Shadowless/core-settings"
[[ $(sha256sum <"$P/.config/Shadowless/Shadowless.conf") == "$before" ]] && pass "migration: 0.3 file unchanged" || fail "migration: 0.3 file unchanged"
check "migration: 0.3 output folder kept" grep -q -- "output_root=$(python3 -Ic 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1], safe=""))' "$P/Clips")" "$P/.config/Shadowless/core-settings"
quit_and_check "$P" migration
agent-gui close rcv-migr >/dev/null 2>&1

# ---- capture (opt-in) --------------------------------------------------------------------------------------------
if (( CAPTURE )); then
    B=$OUT/e2e-bundle; mkdir -p "$B/bin" "$B/engine"
    cp "$R/usr/bin/shadowless-core" "$R/usr/bin/shadowless-app" "$B/bin/"; cp "$R/usr/engine/gpu-screen-recorder" "$B/engine/"
    printf '#!/bin/sh\necho "rc-verify shim of %s"\n' "$IMG" >"$B/test.sh"
    "$REPO/tools/dev/e2e-capture/run.sh" --bundle "$B" --out "$OUT/capture" --scenarios 12,13 >"$OUT/capture.log" 2>&1 \
        && pass "capture: e2e scenarios 12,13 (0.4.0 device PC + Microphone; capture overlays in clips, not on screen)" \
        || fail "capture: e2e scenarios 12,13 (see $OUT/capture/RESULTS.md)"
fi
echo "results: $OUT/RESULTS.txt"; exit $FAIL
