#!/usr/bin/env python3
"""Generate the third-party notice tree for the Shadowless Linux AppImage.

Usage (python3 stdlib only):
  python3 -I tools/release/linux/gen_notices.py --appdir <squashfs-root> [--repo .] [--out licenses/linux/0.4]

Input is an extracted AppDir. Every file (except the legacy bundled licenses/
tree) is mapped to a component:
  * bundled shared libraries -> Arch package of the matching host file
    (pacman -Qo / -Qi), with that package's /usr/share/licenses/<pkg>/ files
  * first-party Rust binaries -> crate closure from `cargo metadata`
  * the GPU Screen Recorder engine -> upstream licences from the shipped source
    tarball plus the pinned UPSTREAM record
  * the AppImage type2 runtime -> preserved notices from the repo
Output is deterministic (sorted, no timestamps, no absolute user paths).
This is a technical inventory, not legal advice.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
from pathlib import Path

LEGACY_LICENSES = "usr/share/doc/shadowless/licenses"
NOTICE_RE = re.compile(
    r"^(licen[cs]es?|copying|copyright|notice|unlicense|patents|authors|copyleft)([-_.].*)?$", re.I)
LICDIR_RE = re.compile(r"^(licen[cs]es?|legal)$", re.I)
LEGACY_IDS = {"GPL": "GPL-2.0-or-later", "GPL2": "GPL-2.0-only", "GPL3": "GPL-3.0-only",
              "LGPL": "LGPL-2.1-or-later", "LGPL2.1": "LGPL-2.1-only", "LGPL3": "LGPL-3.0-only",
              "Apache": "Apache-2.0", "MPL": "MPL-2.0", "BSD": "BSD-3-Clause", "MIT": "MIT"}
COMPILED_TARGET = "x86_64-unknown-linux-gnu"


def default_run(cmd, cwd=None, env=None):
    """Return (returncode, stdout). Injectable in tests."""
    try:
        p = subprocess.run(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE,
                           stderr=subprocess.DEVNULL, check=False)
    except FileNotFoundError:
        return 127, ""
    return p.returncode, p.stdout.decode("utf-8", "replace")


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def is_elf(path):
    try:
        with open(path, "rb") as f:
            return f.read(4) == b"\x7fELF"
    except OSError:
        return False


def safe(name):
    return re.sub(r"[^A-Za-z0-9._+-]", "_", name)


def license_tokens(expr):
    toks = re.split(r"\s+(?:AND|OR|WITH)\s+|[()]|\s+", expr or "")
    return sorted({t for t in toks if t and t not in ("AND", "OR", "WITH")})


class Pacman:
    def __init__(self, run):
        self.run = run
        self._owner = {}
        self._info = {}

    def owner(self, path):
        if path not in self._owner:
            rc, out = self.run(["pacman", "-Qoq", str(path)])
            self._owner[path] = out.strip().splitlines()[0].strip() if rc == 0 and out.strip() else None
        return self._owner[path]

    def info(self, pkg):
        if pkg not in self._info:
            rc, out = self.run(["pacman", "-Qi", pkg])
            fields = {}
            if rc == 0:
                for line in out.splitlines():
                    m = re.match(r"^([A-Za-z][A-Za-z ]*?)\s*:\s*(.*)$", line)
                    if m and m.group(1) not in fields:
                        fields[m.group(1)] = m.group(2).strip()
            self._info[pkg] = fields
        return self._info[pkg]


# ---------------------------------------------------------------- AppDir scan

def scan_appdir(appdir):
    files = []
    for root, dirs, names in os.walk(appdir):
        dirs.sort()
        for n in sorted(names):
            p = Path(root) / n
            rel = p.relative_to(appdir).as_posix()
            if rel == LEGACY_LICENSES or rel.startswith(LEGACY_LICENSES + "/"):
                continue
            files.append(rel)
    return sorted(files)


def classify(rel, elf):
    """Return (kind, key)."""
    if rel.startswith("usr/lib/") and elf:
        return "lib", Path(rel).name
    if rel in ("usr/bin/shadowless-core", "usr/bin/shadowless-app", "usr/bin/shadowless-overlay") \
            or rel.startswith("usr/libexec/shadowless/"):
        return "rust", Path(rel).name
    if rel == "usr/engine/gpu-screen-recorder" or rel.startswith("usr/share/doc/shadowless/engine/"):
        return "gsr", rel
    if rel == "usr/bin/game-catalog.json":
        return "catalog", rel
    if rel.startswith("usr/lib/"):
        return "lib", Path(rel).name
    return "firstparty", rel


# ------------------------------------------------------------- licence files

def collect_notice_files(directory):
    """(relative name, bytes) for licence-like files in a crate/package dir."""
    out = {}
    d = Path(directory)
    if not d.is_dir():
        return out
    for p in sorted(d.iterdir()):
        if p.is_file() and NOTICE_RE.match(p.name):
            out[p.name] = p.read_bytes()
        elif p.is_dir() and LICDIR_RE.match(p.name):
            for q in sorted(p.rglob("*")):
                if q.is_file():
                    out[q.relative_to(d).as_posix()] = q.read_bytes()
    return out


def copy_tree_files(src, dst):
    """Copy all files below src (following symlinks) into dst; return rel names."""
    names = []
    src = Path(src)
    if not src.is_dir():
        return names
    for p in sorted(src.rglob("*")):
        try:
            if p.is_file():
                rel = p.relative_to(src)
                target = dst / rel
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(p, target)
                names.append(rel.as_posix())
        except OSError:
            continue
    return names


def write_text(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


# --------------------------------------------------------------------- crates

def run_cargo_metadata(run, repo, manifest, env):
    cmd = ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
           "--filter-platform", COMPILED_TARGET, "--manifest-path", str(Path(repo) / manifest)]
    rc, out = run(cmd, cwd=str(repo), env=env)
    if rc != 0:
        raise RuntimeError(f"cargo metadata failed for {manifest}")
    return json.loads(out)


def crate_closure(meta):
    """Packages reachable from workspace members through normal/build deps."""
    pk = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, stack = set(), list(meta["workspace_members"])
    while stack:
        i = stack.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes.get(i, {}).get("deps", []):
            kinds = d.get("dep_kinds") or [{"kind": None}]
            if any(k.get("kind") in (None, "build") for k in kinds):
                stack.append(d["pkg"])
    members = set(meta["workspace_members"])
    return [(pk[i], i in members) for i in sorted(seen) if i in pk]


def source_url(pkg):
    src = pkg.get("source") or ""
    if src.startswith("registry+"):
        return f"https://crates.io/crates/{pkg['name']}/{pkg['version']}"
    if src.startswith("git+"):
        return src[4:].split("#")[0].split("?")[0] + ("#" + src.split("#")[1] if "#" in src else "")
    return pkg.get("repository") or ""


def gather_crates(run, repo, manifests, env):
    crates = {}   # (name, version) -> info
    first = {}
    for manifest in manifests:
        label = manifest.split("/")[0] if manifest != "Cargo.toml" else "workspace"
        if manifest.startswith("apps/"):
            label = manifest.split("/")[1]
        meta = run_cargo_metadata(run, repo, manifest, env)
        for pkg, member in crate_closure(meta):
            key = (pkg["name"], pkg["version"])
            if member or not pkg.get("source"):
                first.setdefault(key, {"license": pkg.get("license") or "", "used_by": set()})["used_by"].add(label)
                continue
            c = crates.setdefault(key, {
                "license": pkg.get("license") or pkg.get("license_file") or "",
                "source": source_url(pkg), "dir": str(Path(pkg["manifest_path"]).parent),
                "used_by": set()})
            c["used_by"].add(label)
    return crates, first


def fence(text):
    longest = max([len(m) for m in re.findall(r"`+", text)] + [2])
    return "`" * (longest + 1)


def write_crates_md(out, crates, first):
    groups = {}   # hash -> (text, set(crates))
    missing = []
    for (name, ver), c in sorted(crates.items()):
        files = collect_notice_files(c["dir"])
        if not files:
            missing.append((name, ver))
        c["files"] = sorted(files)
        for fname, data in files.items():
            h = hashlib.sha256(data).hexdigest()
            groups.setdefault(h, (data.decode("utf-8", "replace"), set()))[1].add(f"{name} {ver}")
    lines = ["# Rust crate notices (Linux 0.4)", "",
             "Generated by `tools/release/linux/gen_notices.py` from `cargo metadata --locked --offline`",
             f"(target `{COMPILED_TARGET}`, normal and build dependencies only) for the workspace,",
             "`apps/shadowless-app` and `apps/overlay-layer`. Technical inventory, not legal advice.", "",
             f"Third-party crates: {len(crates)}. First-party workspace members: {len(first)}. "
             f"Distinct licence/notice texts: {len(groups)}.", "",
             "## First-party crates", "",
             "| Crate | Version | Licence | Used by |", "| --- | --- | --- | --- |"]
    for (n, v), c in sorted(first.items()):
        lines.append(f"| {n} | {v} | {c['license'] or 'see repository LICENSE'} | {', '.join(sorted(c['used_by']))} |")
    lines += ["", "## Third-party crates", "",
              "| Crate | Version | Licence (Cargo.toml) | Source | Used by | Notice files |",
              "| --- | --- | --- | --- | --- | --- |"]
    for (n, v), c in sorted(crates.items()):
        lines.append(f"| {n} | {v} | {c['license'] or 'UNKNOWN'} | {c['source']} | "
                     f"{', '.join(sorted(c['used_by']))} | {', '.join(c['files']) or 'none in source'} |")
    lines += ["", "Crates with no licence file in their source (SPDX expression only): "
              + (", ".join(f"{n} {v}" for n, v in missing) if missing else "none"), "",
              "## Licence and notice texts (deduplicated by content)", ""]
    ordered = sorted(groups.values(), key=lambda g: (sorted(g[1])[0], g[0]))
    for text, users in ordered:
        users = sorted(users)
        lines += ["### " + ", ".join(users), ""]
        f = fence(text)
        lines += [f, text.rstrip("\n"), f, ""]
    write_text(out / "CRATES.md", "\n".join(lines))
    return missing, len(groups)


# ----------------------------------------------------------------------- main

class Gen:
    def __init__(self, appdir, repo, out, run=default_run, host_lib_dirs=("/usr/lib", "/usr/lib/pulseaudio"),
                 licenses_dir="/usr/share/licenses", cargo_env=None,
                 manifests=("Cargo.toml", "apps/shadowless-app/Cargo.toml", "apps/overlay-layer/Cargo.toml")):
        self.appdir, self.repo, self.out = Path(appdir), Path(repo), Path(out)
        self.run, self.host_lib_dirs = run, [Path(d) for d in host_lib_dirs]
        self.licenses_dir, self.manifests = Path(licenses_dir), list(manifests)
        self.pacman = Pacman(run)
        env = dict(os.environ if cargo_env is None else cargo_env)
        env.setdefault("RUSTUP_TOOLCHAIN", "stable")
        self.env = env
        self.rows = []          # (file, component, version, licence, source, notice)
        self.pkg_files = {}     # pkg -> [libs]
        self.unresolved = []
        self.fallback = []
        self.stats = {}

    # -- libraries
    def host_file(self, name):
        for d in self.host_lib_dirs:
            p = d / name
            if p.exists():
                return p
        return None

    def do_lib(self, rel):
        name = Path(rel).name
        host = self.host_file(name)
        pkg = self.pacman.owner(host) if host else None
        if not pkg:
            self.unresolved.append(rel)
            self.rows.append((rel, "UNRESOLVED", "", "UNKNOWN", "", "none"))
            return
        self.pkg_files.setdefault(pkg, []).append(rel)

    def finish_packages(self):
        for pkg in sorted(self.pkg_files):
            info = self.pacman.info(pkg)
            version = info.get("Version", "")
            lic = info.get("Licenses", "") or "UNKNOWN"
            url = info.get("URL", "")
            dst = self.out / safe(pkg)
            copied = copy_tree_files(self.licenses_dir / pkg, dst)
            notice = "package"
            if not copied:
                notice = "spdx-fallback"
                spdx = self.licenses_dir / "spdx"
                got = []
                for tok in license_tokens(lic):
                    f = spdx / (tok + ".txt")
                    if not f.is_file() and tok in LEGACY_IDS:
                        f = spdx / (LEGACY_IDS[tok] + ".txt")
                        tok = f"{tok} (legacy Arch id, approximated by {LEGACY_IDS[tok]})"
                    if f.is_file():
                        write_text(dst / "spdx" / f.name, f.read_text(encoding="utf-8", errors="replace"))
                        got.append(tok)
                if not got:
                    notice = "none"
                self.fallback.append((pkg, notice))
                write_text(dst / "NOTICE-FALLBACK.txt",
                           f"Arch package {pkg} {version} ships no files under /usr/share/licenses/{pkg}/.\n"
                           f"Declared licence: {lic}\n"
                           + ("Standard SPDX texts for the declared identifiers were copied from the Arch "
                              "`licenses` package (spdx/): " + ", ".join(got) + ".\n" if got else
                              "No standard text was available for the declared identifiers.\n")
                           + "Component-specific copyright statements are NOT included; consult upstream.\n")
            write_text(dst / "COMPONENT.txt",
                       f"component: {pkg}\nversion: {version}\nlicence: {lic}\nupstream: {url}\n"
                       f"source: Arch Linux package {pkg}-{version} (PKGBUILD/sources via the Arch package archive)\n"
                       f"notice-files: {notice}\nlibraries:\n"
                       + "".join(f"  {Path(f).name}\n" for f in sorted(self.pkg_files[pkg])))
            src = f"{url} ; arch-pkg:{pkg}-{version}"
            for f in sorted(self.pkg_files[pkg]):
                self.rows.append((f, pkg, version, lic, src, notice))
        self.stats["packages"] = len(self.pkg_files)

    # -- gsr
    def do_gsr(self, files):
        upstream = {}
        up = self.appdir / "usr/share/doc/shadowless/engine/UPSTREAM"
        if up.is_file():
            for line in up.read_text(encoding="utf-8", errors="replace").splitlines():
                if "=" in line and not line.startswith("#"):
                    k, v = line.split("=", 1)
                    upstream[k.strip()] = v.strip()
        tarball = self.appdir / "usr/share/doc/shadowless/engine/gsr-source.tar.gz"
        dst = self.out / "gpu-screen-recorder"
        found = []
        digest = ""
        if tarball.is_file():
            digest = sha256_file(tarball)
            with tarfile.open(tarball) as tf:
                for m in sorted(tf.getmembers(), key=lambda m: m.name):
                    parts = m.name.split("/", 1)
                    inner = parts[1] if len(parts) > 1 else ""
                    base = inner.rsplit("/", 1)[-1]
                    if m.isfile() and inner and (NOTICE_RE.match(base) or base.startswith("LICENSE")
                                                 or inner.startswith("external_licenses/")):
                        data = tf.extractfile(m).read()
                        write_text(dst / "source-licenses" / inner, data.decode("utf-8", "replace"))
                        found.append(inner)
        lic = upstream.get("license", "GPL-3.0-only")
        write_text(dst / "SOURCE.txt",
                   "GPU Screen Recorder (engine, run as a separate process by Shadowless)\n"
                   f"licence: {lic}\nupstream: {upstream.get('url', '')}\n"
                   f"upstream tag: {upstream.get('tag', '')}\nupstream commit: {upstream.get('commit', '')}\n"
                   "modifications: ordered patch series under usr/share/doc/shadowless/engine/patches/\n"
                   "corresponding source shipped inside the AppImage: usr/share/doc/shadowless/engine/gsr-source.tar.gz\n"
                   f"gsr-source.tar.gz sha256: {digest or 'not present'}\n"
                   "build recipe: usr/share/doc/shadowless/engine/{build.sh,UPSTREAM,PROVENANCE.md}\n"
                   "Licence texts found in the source tarball are under source-licenses/.\n")
        src = f"{upstream.get('url', '')} tag {upstream.get('tag', '')} {upstream.get('commit', '')}".strip()
        for f in files:
            self.rows.append((f, "gpu-screen-recorder", upstream.get("tag", ""), lic, src, "source-tarball"))
        self.stats["gsr_license_files"] = len(found)

    # -- runtime
    def do_runtime(self):
        dst = self.out / "appimage-type2-runtime"
        sha = ""
        bm = self.appdir / "usr/share/doc/shadowless/BUNDLE_MANIFEST.txt"
        if bm.is_file():
            for line in bm.read_text(encoding="utf-8", errors="replace").splitlines():
                m = re.match(r"Packaging tool runtime:\s*([0-9a-f]{64})", line)
                if m:
                    sha = m.group(1)
        old = self.repo / "licenses/third-party/linux/appimage-runtime"
        names = copy_tree_files(old, dst / "preserved-notices")
        write_text(dst / "COMPONENT.txt",
                   "component: AppImage type2 runtime (prefix of the .AppImage file, not in the AppDir)\n"
                   "upstream: https://github.com/AppImage/type2-runtime\n"
                   f"runtime-x86_64 sha256: {sha or 'unknown'}\n"
                   "licence: MIT (runtime) with statically linked fuse (LGPL-2.1-only), squashfuse (BSD-2-Clause),\n"
                   "  musl (MIT), zlib (Zlib), zstd (BSD-3-Clause/GPL-2.0 dual) and mimalloc (MIT)\n"
                   "  [from the notices preserved from the 0.3 tree; verify against the pinned runtime build]\n"
                   f"preserved-notices: {len(names)} files copied from the repo's 0.3 tree\n")
        self.rows.append(("(AppImage runtime prefix)", "appimage-type2-runtime", sha[:16],
                          "MIT AND LGPL-2.1-only AND BSD-2-Clause AND Zlib AND BSD-3-Clause",
                          "https://github.com/AppImage/type2-runtime", "repo-preserved"))

    def run_all(self):
        files = scan_appdir(self.appdir)
        gsr, rust, first, catalog = [], [], [], []
        elf_count = 0
        for rel in files:
            elf = is_elf(self.appdir / rel)
            elf_count += elf
            kind, _ = classify(rel, elf)
            if kind == "lib":
                self.do_lib(rel)
            elif kind == "gsr":
                gsr.append(rel)
            elif kind == "rust":
                rust.append(rel)
            elif kind == "catalog":
                catalog.append(rel)
            else:
                first.append(rel)
        self.stats["elf"] = elf_count
        self.stats["libs"] = sum(len(v) for v in self.pkg_files.values()) + len(self.unresolved)
        self.finish_packages()
        self.do_gsr(gsr)
        self.do_runtime()

        crates, firstp = gather_crates(self.run, self.repo, self.manifests, self.env)
        missing, ntexts = write_crates_md(self.out, crates, firstp)
        self.stats.update(crates=len(crates), first_party_crates=len(firstp), crate_texts=ntexts,
                          crates_without_files=len(missing))
        crate_lic = "see CRATES.md"
        for f in rust:
            self.rows.append((f, "shadowless (first-party Rust binary)", "0.4.0",
                              "GPL-2.0-or-later (statically linked crates: " + crate_lic + ")",
                              "https://github.com/Zefth051/Shadowless ; CRATES.md", "CRATES.md"))
        lic_text = self.repo / "LICENSE"
        if lic_text.is_file():
            write_text(self.out / "shadowless" / "LICENSE", lic_text.read_text(encoding="utf-8", errors="replace"))
        for f in catalog:
            self.rows.append((f, "game-catalog", "", "MIT",
                              "https://github.com/markterence/discord-quest-completer (src/assets/gamelist.json); "
                              "notice in THIRD_PARTY_NOTICES.md", "THIRD_PARTY_NOTICES.md"))
        for f in first:
            self.rows.append((f, "shadowless", "0.4.0", "GPL-2.0-or-later",
                              "https://github.com/Zefth051/Shadowless", "shadowless/LICENSE"))
        self.write_inventory()
        self.write_index()
        self.check_no_personal_paths()

    def write_inventory(self):
        lines = ["file\tcomponent\tversion\tlicence\tsource\tnotice"]
        for r in sorted(self.rows):
            lines.append("\t".join(x.replace("\t", " ").replace("\n", " ") for x in r))
        write_text(self.out / "INVENTORY.tsv", "\n".join(lines) + "\n")

    def write_index(self):
        s = self.stats
        lines = ["# Linux 0.4 third-party notices", "",
                 "Generated by `tools/release/linux/gen_notices.py`; do not edit by hand.",
                 "Technical inventory, not legal advice. See `docs/release/LINUX_REDISTRIBUTION_040.md`.", "",
                 "- `INVENTORY.tsv`: every shipped file -> component -> version -> licence -> source -> notice origin",
                 "- `CRATES.md`: Rust crate closure with deduplicated licence texts",
                 "- one folder per component (Arch package name, `gpu-screen-recorder`, `appimage-type2-runtime`, `shadowless`)", "",
                 f"Bundled libraries: {s['libs']} in {s['packages']} Arch packages; "
                 f"unresolved: {len(self.unresolved)}. Package versions are those installed on the generating host "
                 "(the bundled bytes are patched by linuxdeploy, so they cannot be compared byte for byte); "
                 "regenerate on the build host that produced the AppImage.",
                 f"Packages without own licence files (fallback used): {len(self.fallback)}.",
                 f"Rust crates: {s['crates']} third-party, {s['first_party_crates']} first-party."]
        if self.unresolved:
            lines += ["", "Unresolved libraries: " + ", ".join(sorted(self.unresolved))]
        if self.fallback:
            lines += ["", "Fallback packages: " + ", ".join(f"{p} ({n})" for p, n in sorted(self.fallback))]
        write_text(self.out / "README.md", "\n".join(lines) + "\n")

    def check_no_personal_paths(self):
        for name in ("INVENTORY.tsv", "CRATES.md", "README.md"):
            text = (self.out / name).read_text(encoding="utf-8")
            if re.search(r"/home/[A-Za-z0-9_.-]+", text):
                raise RuntimeError(f"personal path in generated {name}")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--appdir", required=True, help="extracted AppDir (squashfs-root)")
    ap.add_argument("--repo", default=".", help="repository root")
    ap.add_argument("--out", default=None, help="output dir (default <repo>/licenses/linux/0.4)")
    args = ap.parse_args(argv)
    repo = Path(args.repo).resolve()
    out = Path(args.out) if args.out else repo / "licenses/linux/0.4"
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    g = Gen(args.appdir, repo, out)
    g.run_all()
    print(json.dumps({**g.stats, "unresolved": sorted(g.unresolved),
                      "fallback": sorted(g.fallback)}, indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
