#!/usr/bin/env python3
"""Pre-push audit of a branch about to be published. READ-ONLY. usage: audit_publish.py [--dev REF] [--remote NAME] BRANCH_WORKTREE
Exit 0 only when no BLOCKER is found. WARN items need a human look but do not block.
Checks: reachable-history separation from the dev branch, commit messages, new objects (size/binary/generated/submodules/vendored code),
secrets scanner, personal data, restore tokens, unreleased-security wording, licences (vendored + cargo), workflow triggers/permissions/
publishing primitives/secrets/artifacts/downloads."""
import argparse, fnmatch, json, os, re, subprocess, sys
ap = argparse.ArgumentParser(); ap.add_argument("worktree"); ap.add_argument("--dev", default="dev/0.4.0-unified"); ap.add_argument("--remote", default="shadowless")
ap.add_argument("--exceptions", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "publish_exceptions.tsv"))
ap.add_argument("--private-target", action="store_true", help="Warn on unreleased-security wording in files for a verified private target")
a = ap.parse_args(); wt = os.path.abspath(a.worktree)
def g(*args, cwd=wt, check=True):
    r = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, errors="replace")
    if check and r.returncode: raise SystemExit(f"git {' '.join(args)}: {r.stderr.strip()}")
    return r.stdout
blockers, warns = [], []
def B(m): blockers.append(m); print("BLOCKER:", m)
def W(m): warns.append(m); print("WARN:   ", m)
def ok(m): print("ok:     ", m)
head = g("rev-parse", "HEAD").strip(); branch = g("rev-parse", "--abbrev-ref", "HEAD").strip()
print(f"auditing {branch} @ {head[:9]} in {wt}")

# 1. reachable history
new = g("rev-list", "HEAD", "--not", f"--remotes={a.remote}").split()
dev_only = set(g("rev-list", a.dev, "--not", f"--remotes={a.remote}").split())
leak = [c for c in new if c in dev_only]
(B if leak else ok)(f"{len(leak)} development-only commit(s) reachable from the branch" if leak else f"none of the {len(dev_only)} development-only commits is reachable ({len(new)} new commit(s) to publish)")
for c in new:
    par = g("rev-list", "--parents", "-n1", c).split()[1:]
    if len(par) > 1:
        pub = g("branch", "-r", "--contains", par[1]).strip()
        (ok if pub else B)(f"merge commit {c[:9]}: second parent {par[1][:9]} " + (f"is public ({pub.splitlines()[0].strip()})" if pub else "is NOT public"))
if g("rev-parse", "--is-shallow-repository").strip() == "true": W("shallow clone")
# 2. messages + authors
SENS = r"pkexec|polkit|cap_sys_admin|setcap|privilege.?escalat|vulnerab|exploit|\bCVE-\d|TOCTOU|threat.?model|unpatched|0-?day|digest.*(attacker|caller)"
CTX = r"same-?uid|same-?user"   # legitimate design wording is common: WARN with context for human review
msgs = g("log", "--format=%H%x00%an <%ae>%x00%B%x01", "HEAD", "--not", f"--remotes={a.remote}")
for ent in [e for e in msgs.split("\x01") if "\x00" in e]:
    h, au, body = ent.strip("\n").split("\x00", 2)
    if not re.search(r"@users\.noreply\.github\.com>", au): W(f"{h[:9]} author {au} (non-noreply address)")
    if re.search(SENS, body, re.I): B(f"{h[:9]} commit message matches security wording: {body.splitlines()[0][:70]}")
ok("commit messages scanned")
# 3. new objects
objs = g("rev-list", "--objects", "HEAD", "--not", f"--remotes={a.remote}").splitlines()
paths = {}
for l in objs:
    p = l.split(" ", 1)
    if len(p) == 2: paths[p[0]] = p[1]
blobs = []
for h, p in paths.items():
    t = g("cat-file", "-t", h).strip()
    if t == "blob": blobs.append((h, p, int(g("cat-file", "-s", h))))
print(f"new blobs: {len(blobs)}, {sum(b[2] for b in blobs)/1048576:.2f} MB")
# Reviewed false positives (owner rule 2026-12-12): one line per exact path + git blob + check, with a justification.
# Only these checks can be waived; secrets, tokens, security wording, history and workflow checks never can.
# A changed file has a new blob id, so it is audited again and its old line is reported as stale.
WAIVABLE = {"generated", "vendored", "binary", "personal"}
EXC, used = {}, set()
if os.path.exists(a.exceptions):
    for n, line in enumerate(open(a.exceptions, encoding="utf-8"), 1):
        if not line.strip() or line.startswith("#"): continue
        f = line.rstrip("\n").split("\t")
        if len(f) != 5 or f[2] not in WAIVABLE or not re.fullmatch(r"[0-9a-f]{40}", f[1]) or re.search(r"[*?\[\]]", f[0]) \
                or f[0].endswith("/") or len(f[4].strip()) < 20 or (f[2] == "personal") != bool(f[3].strip()):
            B(f"invalid exception line {n} in {os.path.basename(a.exceptions)} (path, blob, check, literal, justification)"); continue
        EXC.setdefault((f[0], f[1], f[2]), set()).add(f[3].strip().lower())
def waived(h, p, check, literal=None):
    k = (p, h, check)
    if k not in EXC or (literal is not None and literal.lower() not in EXC[k]): return False
    used.add(k); return True
GEN = re.compile(r"(^|/)(target|__pycache__|node_modules|bin|obj|build)/|\.(pyc|o|obj|dll|exe|so|dylib|a|lib|7z|zip|bin|log|db)$|last-results\.json|picker\.log|\.env$|credentials|secrets?\.", re.I)
for h, p, sz in blobs:
    if GEN.search(p) and not waived(h, p, "generated"): B(f"generated/binary/secret-looking file: {p}")
    if sz > 1_000_000: B(f"large file {p} ({sz} bytes)")
    elif sz > 200_000: W(f"sizeable file {p} ({sz} bytes)")
if os.path.exists(os.path.join(wt, ".gitmodules")): B(".gitmodules present")
for l in g("ls-tree", "-r", "HEAD").splitlines():
    if l.startswith("160000"): B(f"submodule/gitlink: {l.split(chr(9))[1]}")
VEND = re.compile(r"(third_party|vendor|licenses/|mpvqt|\.patch$)", re.I)
for h, p, sz in blobs:
    if VEND.search(p) and not waived(h, p, "vendored"): B(f"vendored/third-party content not reviewed: {p}")
# 4. secrets scanner (repo tool, full history)
# Scan exactly the history that would be pushed: a single-branch clone of this branch (the mirror worktree shares
# its object store with private development refs, which `--all` would otherwise include).
import tempfile
with tempfile.TemporaryDirectory() as tmpd:
    g("clone", "-q", "--no-local", "--single-branch", "--branch", branch, wt, os.path.join(tmpd, "c"), cwd=tmpd)
    r = subprocess.run([sys.executable, "-I", os.path.join(wt, "tools/check_secrets.py"), "--history", "--root", os.path.join(tmpd, "c")], cwd=os.path.join(tmpd, "c"), capture_output=True, text=True)
(ok if r.returncode == 0 else B)("check_secrets --history (published branch only): " + (r.stdout.strip().splitlines() or ["?"])[-1])
# 5-6. content scans over new blobs
PERS = re.compile(r"/home/[A-Za-z0-9._-]+|/Users/[A-Za-z0-9._-]+|C:\\Users\\[A-Za-z0-9._-]+|thiagozcrs|[A-Za-z0-9._%+-]+@(gmail|outlook|hotmail|yahoo|proton(mail)?)\.[a-z]+|duo-worktrees|\.claude|\.codex", re.I)
TOK = re.compile(r"restore_?token['\"]?\s*[:=]\s*['\"]?([A-Za-z0-9_-]{20,})", re.I)
SECR = re.compile(r"(ghp_|gho_|github_pat_|AKIA|-----BEGIN [A-Z ]*PRIVATE KEY|xox[baprs]-|sk-[A-Za-z0-9]{20,}|AIza[0-9A-Za-z_-]{30})")
for h, p, sz in blobs:
    if sz > 2_000_000: continue
    raw = subprocess.run(["git", "cat-file", "-p", h], cwd=wt, capture_output=True).stdout
    if b"\0" in raw[:4096]:
        if not waived(h, p, "binary"): B(f"binary content in {p}")
        continue
    t = raw.decode("utf-8", "replace")
    for m in PERS.finditer(t):
        if waived(h, p, "personal", m.group(0)): continue
        B(f"personal/local data in {p}: {m.group(0)[:40]}"); break
    for m in TOK.finditer(t):
        v = m.group(1)
        if len(set(v)) > 6: B(f"possible restore token value in {p}")
        break
    if SECR.search(t): B(f"secret-looking string in {p}")
    for mm in re.finditer(CTX, t, re.I):
        W(f"review wording in {p}: ...{t[max(0,mm.start()-30):mm.end()+40]!r}..."); break
    m = re.search(SENS, t, re.I)
    if m: (W if a.private_target else B)(f"unreleased-security wording in {p}: '{m.group(0)}' (publish only after the issue is fixed)")
# 7. licences: cargo dependency licences (informational) + vendored (above)
for d in ("", "apps/overlay-win", "prototypes/ui-slint"):
    mp = os.path.join(wt, d, "Cargo.toml")
    if os.path.exists(mp):
        r = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--manifest-path", mp], capture_output=True, text=True, env={**os.environ, "RUSTUP_TOOLCHAIN": os.environ.get("RUSTUP_TOOLCHAIN", "stable")})
        if r.returncode:
            W(f"cargo metadata failed for {d or '.'} (licence list skipped): {r.stderr.strip()[-80:]}"); continue
        pk = json.loads(r.stdout)["packages"]; lic = {}
        for q in pk: lic.setdefault(q.get("license") or "UNKNOWN", []).append(q["name"])
        copyleft = {k: v for k, v in lic.items() if re.search(r"GPL|AGPL|LGPL|UNKNOWN", k)}
        print(f"licences [{d or 'workspace'}]: {len(pk)} packages; copyleft/unknown groups: " + (", ".join(f"{k}: {len(v)}" for k, v in copyleft.items()) or "none"))
        if "UNKNOWN" in lic: W(f"{d or 'workspace'}: packages without licence metadata: {lic['UNKNOWN'][:5]}")
# 8-10. workflows
try: import yaml
except ImportError: B("PyYAML missing: cannot audit workflows"); yaml = None
if yaml:
    wfdir = os.path.join(wt, ".github/workflows")
    for f in sorted(os.listdir(wfdir)):
        if not f.endswith(".yml"): continue
        raw = open(os.path.join(wfdir, f), encoding="utf-8").read(); d = yaml.safe_load(raw); on = d.get(True, d.get("on", {})) or {}
        if isinstance(on, list): on = {k: {} for k in on}
        if isinstance(on, str): on = {on: {}}
        push = on.get("push"); runs_on_push = False
        if "push" in on:
            br = (push or {}).get("branches") if isinstance(push, dict) else None
            runs_on_push = br is None and not (push or {}).get("tags") if isinstance(push, dict) else True
            if br: runs_on_push = any(fnmatch.fnmatch(branch, b) for b in br)
        other = [k for k in on if k not in ("push", "workflow_dispatch")]
        tag = "ACTIVATES on push" if runs_on_push else "manual/other"
        print(f"workflow {f}: {tag}; triggers {list(on)}")
        if not runs_on_push: 
            if any(k in on for k in ("pull_request", "pull_request_target", "release", "schedule", "workflow_run", "create", "delete")): W(f"{f}: also triggers on {[k for k in on if k in ('pull_request','pull_request_target','release','schedule','workflow_run','create','delete')]} (not this branch's push)")
            continue
        if "pull_request_target" in on: B(f"{f}: pull_request_target")
        perms = [d.get("permissions")] + [j.get("permissions") for j in d.get("jobs", {}).values()]
        flat = json.dumps(perms)
        if re.search(r"write|id-token", flat): B(f"{f}: write/id-token permissions {flat}")
        if d.get("permissions") is None: B(f"{f}: no top-level permissions block (defaults may be broader)")
        if re.search(r"\$\{\{\s*secrets\.(?!GITHUB_TOKEN)", raw): B(f"{f}: references secrets")
        for pat, why in ((r"gh release|softprops|create-release|action-gh-release", "release publishing"), (r"git push|git tag|git commit", "git writes"), (r"runs-on:.*self-hosted", "self-hosted runner"),
                         (r"ngrok|cloudflared|tailscale|tmate|upterm|sshd|--tunnel|remote-?desktop|\\brdp\\b", "remote access"), (r"windows-(11|latest-xl)|ubuntu-\d+\.\d+-(\d+core|arm)|-large|-xlarge|macos", "possibly paid runner")):
            if re.search(pat, raw, re.I): B(f"{f}: {why} ({pat})")
        for jn, j in d.get("jobs", {}).items():
            for st in j.get("steps", []):
                if "upload-artifact" in str(st.get("uses", "")):
                    cond = (str(j.get("if", "")) + " " + str(st.get("if", "")))
                    if re.search(r"pull_request|workflow_dispatch", cond): print(f"  artifact step in {f}:{jn} is gated: {cond.strip()[:70]}")
                    else: B(f"{f}:{jn}: upload-artifact runs on push (public repo => world-readable)")
        for m in re.finditer(r"(Invoke-WebRequest|curl |wget |pip install[^\n]*|pacman -S[^\n]*|rustup target add[^\n]*|cargo install[^\n]*|choco |winget )", raw): print(f"  download/install in {f}: {m.group(0).strip()[:90]}")
        for m in re.finditer(r"pip install[^\n]*", raw):
            if "==" not in m.group(0): W(f"{f}: unpinned pip install: {m.group(0)[:70]}")
        for m in re.finditer(r"uses:\s*([^\s@]+)@([^\s#]+)", raw):
            if not re.fullmatch(r"[0-9a-f]{40}", m.group(2)): W(f"{f}: action not pinned by SHA: {m.group(1)}@{m.group(2)}")
for k in sorted(EXC):
    (ok if k in used else W)(f"exception {k[2]} {k[0]} @{k[1][:9]}: " + ("applied" if k in used else "not applied (content changed or not published): re-audit or remove"))
print(f"\nSUMMARY: {len(blockers)} blocker(s), {len(warns)} warning(s)")
sys.exit(1 if blockers else 0)
