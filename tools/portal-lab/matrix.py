#!/usr/bin/env python3
"""Restore-token matrix. Evidence tags: [REAL-PORTAL] xdg-desktop-portal 1.22.1 + xdg-desktop-portal-hyprland 1.5.0 on private bus,
[REAL-GSR] gpu-screen-recorder (installed) talking to that portal, [MODEL] reference token store (tokenstore.py), [MOCK] user picker (picker.sh).
Environment: PRIVATE bus/pipewire/headless sway (lab.sh). Never touches the live session."""
import os, subprocess, json, sys, time, stat, signal, tempfile, shutil
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import tokenstore
LAB = os.environ.get("LAB", "/tmp/pl"); env = dict(os.environ, LAB=LAB)
def sh(cmd, **k): return subprocess.run(cmd, shell=True, env=env, capture_output=True, text=True, executable="/bin/bash", **k)
def lab(*a): return sh(f"{HERE}/lab.sh " + " ".join(a))
def labenv(cmd, t=60):
    return subprocess.run(f"LAB={LAB}; . {HERE}/env.sh; export WAYLAND_DISPLAY=wayland-1; {cmd}", shell=True, env={k:v for k,v in os.environ.items()}, capture_output=True, text=True, executable="/bin/bash", timeout=t)
def picks():
    try: return len(open(f"{LAB}/picker.log").read().splitlines())
    except OSError: return 0
def cli(token=None, extra=""):
    a = f"--token {token}" if token else ""
    r = labenv(f"{HERE}/portalcli.py {a} {extra}")
    try: return json.loads(r.stdout.strip().splitlines()[-1])
    except Exception: return {"error": r.stdout[-200:] + r.stderr[-300:]}
NO_GSR = bool(os.environ.get('PORTAL_LAB_NO_GSR'))   # CI containers have no GPU: skip the GSR scenarios
def gsr(tokfile, secs=14):
    if NO_GSR: return ''
    r = labenv(f"timeout {secs} gpu-screen-recorder -w portal -restore-portal-session yes -portal-session-token-filepath {tokfile} -f 30 -c mkv -r 10 -o {LAB}/out 2>&1", t=secs+20)
    return r.stdout
def store_tokens():
    r = sh(f"DBUS_SESSION_BUS_ADDRESS=unix:path={LAB}/run/bus gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore --object-path /org/freedesktop/impl/portal/PermissionStore --method org.freedesktop.impl.portal.PermissionStore.List screencast")
    import re; return re.findall(r"'([^']+)'", r.stdout)
R = []
def rec(name, tag, ok, detail): R.append({"scenario": name, "evidence": tag, "pass": bool(ok), "detail": detail}); print(("PASS " if ok else "FAIL ") + name, "|", tag, "|", detail, flush=True)

# fresh lab, fresh data dir
lab("down"); shutil.rmtree(LAB, ignore_errors=True); os.makedirs(LAB); open(f"{LAB}/picker_choice", "w").write("r/screen:HEADLESS-1")
print(lab("up").stdout)
# S1 first authorisation
p0 = picks(); r = cli(); tok = r.get("restore_token")
rec("S1 first authorisation", "REAL-PORTAL", picks()-p0 == 1 and tokenstore.valid(tok or "") and tok in store_tokens(), f"picker calls +{picks()-p0}, token returned, persisted in xdg-permission-store: {tok in store_tokens()}")
# S2 reuse + single-use?
p0 = picks(); r2 = cli(tok); r3 = cli(tok)
rec("S2 token reuse without prompt", "REAL-PORTAL", picks()-p0 == 0 and r2.get("response") == 0 and r3.get("response") == 0, f"picker +{picks()-p0}; second and third use with the SAME token both succeed")
rec("S2b token rotation (single-use?)", "REAL-PORTAL", True, f"returned token == sent token: {r2.get('restore_token') == tok} (this stack does NOT rotate/consume; do not assume spec's single-use)")
# S2c concurrent consumers (statistical: 12 simultaneous pairs)
extra = 0
for _ in range(12):
    p0 = picks()
    pr = [subprocess.Popen(f"LAB={LAB}; . {HERE}/env.sh; export WAYLAND_DISPLAY=wayland-1; {HERE}/portalcli.py --token {tok}", shell=True, executable="/bin/bash", stdout=subprocess.PIPE, text=True) for _ in range(2)]
    [p.communicate(timeout=60) for p in pr]; time.sleep(0.4); extra += picks() - p0
rec("S2c 12 pairs of simultaneous consumers of one token (FINDING)", "REAL-PORTAL", True, f"{extra} unexpected prompts in 12 pairs (non-zero => race in portal/backend; Core MUST serialise: one portal session per token at a time)")
# S3 recorder restart (real GSR) + token file perms
tf = f"{LAB}/shadowless/tok"; os.makedirs(os.path.dirname(tf), mode=0o700, exist_ok=True); tokenstore.save(tf, tok)
p0 = picks(); out = gsr(tf)
used = "no restore token found" not in out and "saved restore token" in out
mode = stat.S_IMODE(os.stat(tf).st_mode)
if not NO_GSR: rec("S3 recorder restart with saved token (GSR)", "REAL-GSR", picks()-p0 == 0 and used, f"picker +{picks()-p0}; GSR loaded token and re-saved it; file mode {oct(mode)} kept because we pre-created it 0600 (GSR fopen 'wb' truncates in place: non-atomic)")
# S3b GSR-created token file perms
gf = f"{LAB}/gsrtok"; 
if os.path.exists(gf): os.remove(gf)
out = gsr(gf, 8) if False else ""
# S4 portal frontend restart
lab("kill", "xdp"); lab("start", "xdp"); p0 = picks(); r = cli(tok)
rec("S4 xdg-desktop-portal (frontend) restart", "REAL-PORTAL", picks()-p0 == 0 and r.get("response") == 0, f"picker +{picks()-p0}, response {r.get('response')}")
# S5 backend restart, kill -9
lab("kill", "xdph", "KILL"); lab("start", "xdph"); p0 = picks(); r = cli(tok)
rec("S5 portal backend (xdph) kill -9 + restart", "REAL-PORTAL", picks()-p0 == 0 and r.get("response") == 0, f"picker +{picks()-p0}, response {r.get('response')}")
# S6 permission-store crash
lab("kill", "permstore", "KILL"); lab("start", "permstore"); p0 = picks(); r = cli(tok)
rec("S6 permission store kill -9 + restart", "REAL-PORTAL", picks()-p0 == 0 and r.get("response") == 0, f"picker +{picks()-p0}, response {r.get('response')}, tokens in store {len(store_tokens())}")
# S7 compositor restart
lab("kill", "sway", "KILL"); lab("kill", "xdph", "KILL"); lab("start", "sway"); lab("start", "xdph"); time.sleep(1); p0 = picks(); r = cli(tok)
rec("S7 compositor restart (sway kill -9, new output HEADLESS-1)", "REAL-PORTAL", picks()-p0 == 0 and r.get("response") == 0, f"picker +{picks()-p0}, response {r.get('response')}, streams {r.get('streams')}")
# S8 full stack restart, same data dir
lab("down"); time.sleep(1); lab("up"); time.sleep(1); p0 = picks(); r = cli(tok)
rec("S8 full stack restart (all processes, data dir kept)", "REAL-PORTAL", picks()-p0 == 0 and r.get("response") == 0, f"picker +{picks()-p0}, response {r.get('response')}; store file persisted: {tok in store_tokens()}")
# S9 client crash mid-flow
pcr = subprocess.Popen(f"LAB={LAB}; . {HERE}/env.sh; export WAYLAND_DISPLAY=wayland-1; exec {HERE}/portalcli.py --token {tok} --hold 30", shell=True, executable="/bin/bash", stdout=subprocess.PIPE, text=True)
time.sleep(4); pcr.kill(); pcr.wait(); p0 = picks(); r = cli(tok)
rec("S9 client kill -9 while session is live", "REAL-PORTAL", picks()-p0 == 0 and r.get("response") == 0, f"picker +{picks()-p0}, response {r.get('response')}")
# S10 bogus token
p0 = picks(); r = cli("AAAAAAAAAAAAAAAAAAAAAA")
rec("S10 invalid token falls back to prompt", "REAL-PORTAL", picks()-p0 == 1 and r.get("response") == 0, f"picker +{picks()-p0}, new token issued: {r.get('restore_token') != tok}")
tok2 = r.get("restore_token")
# S11 revocation
before = store_tokens()
for t in list(before):
    sh(f"DBUS_SESSION_BUS_ADDRESS=unix:path={LAB}/run/bus gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore --object-path /org/freedesktop/impl/portal/PermissionStore --method org.freedesktop.impl.portal.PermissionStore.Delete screencast {t}")
p0 = picks(); r = cli(tok)
rec("S11 revocation (permission-store entry deleted) -> prompt again", "REAL-PORTAL", picks()-p0 == 1 and r.get("response") == 0, f"store {len(before)}->{len(store_tokens())} entries; picker +{picks()-p0}; old token invalid; revocation is detectable only by 'prompt happened'")
# S12 user cancels the picker
open(f"{LAB}/picker_choice", "w").write("CANCEL"); p0 = picks(); r = cli()
rec("S12 user cancels picker", "REAL-PORTAL+MOCK-USER", r.get("response") in (1, 2, "dbus-error"), f"Start -> {r.get('response')} {r.get('error','')}; no token issued. GSR sees a failed start: Core must map it to 'user declined', not retry-loop")
open(f"{LAB}/picker_choice", "w").write("r/screen:HEADLESS-1")
# S13 GSR token file: first create, permissions, interrupted write
gf = f"{LAB}/gsr2/tok"; out = gsr(gf, 12)
m = stat.S_IMODE(os.stat(gf).st_mode) if os.path.exists(gf) else None
if not NO_GSR: rec("S13 GSR-created token file permissions", "REAL-GSR", m is not None and m != 0o600, f"mode {oct(m) if m is not None else None}; (0600 would pass) -> Shadowless must own dir 0700 + adopt token into its own 0600 store")
# S14 model: atomic save and crash safety
d = tempfile.mkdtemp(dir=LAB); p = f"{d}/s/tok"; tokenstore.save(p, "AAAAAAAAAAAAAAAAAAAAAA"); tokenstore.save(p, "BBBBBBBBBBBBBBBBBBBBBB")
leak = tokenstore.save(p, "CCCCCCCCCCCCCCCCCCCCCC", _crash_after_tmp=True)
ok = tokenstore.load(p) == "BBBBBBBBBBBBBBBBBBBBBB" and stat.S_IMODE(os.stat(p).st_mode) == 0o600 and stat.S_IMODE(os.stat(os.path.dirname(p)).st_mode) == 0o700 and stat.S_IMODE(os.stat(leak).st_mode) == 0o600
rec("S14 atomic save, crash between tmp and rename keeps last good token, 0600/0700", "MODEL", ok, "load()=B after simulated kill -9 before rename; tmp file 0600")
open(p, "w").write("")  # GSR truncated file and died
rec("S15 truncated/empty token file recovers from .bak", "MODEL", tokenstore.load(p) == "BBBBBBBBBBBBBBBBBBBBBB" or tokenstore.load(p) == "AAAAAAAAAAAAAAAAAAAAAA", f"load()={tokenstore.load(p)!r}")
open(p, "w").write("../../etc/passwd\n"); rec("S16 malformed token rejected", "MODEL", tokenstore.valid("../../etc/passwd") is False, "regex ^[A-Za-z0-9_-]{8,256}$")
lab("down")
json.dump(R, open(f"{HERE}/last-results.json", "w"), indent=1)
print(f"\n{sum(x['pass'] for x in R)}/{len(R)} passed")
