#!/usr/bin/env bash
# Reproducible build of the Shadowless engine: pinned upstream GSR + the patch series in patches/.
# usage: build.sh [--work DIR] [--no-build] [--source-tarball OUT.tar.gz]
# Needs: git, meson, ninja, a C toolchain and the GSR build dependencies. Nothing is installed or run on the desktop.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
work=""; build=1; tarball=""
while [ $# -gt 0 ]; do case $1 in
  --work) work=$2; shift 2;; --no-build) build=0; shift;; --source-tarball) tarball=$2; shift 2;;
  *) echo "unknown option $1" >&2; exit 2;; esac; done
# shellcheck disable=SC1091
source <(grep -E '^(url|tag|commit)=' "$here/UPSTREAM")
url=${GSR_UPSTREAM_URL:-$url}           # a local mirror may replace the URL; the commit pin still applies
[ -n "$work" ] || work=$(mktemp -d -p "${TMPDIR:-/tmp}" shadowless-gsr.XXXXXX)
[ ! -e "$work/src" ] || { echo "$work/src exists; choose a fresh --work directory" >&2; exit 2; }
mkdir -p "$work"
git clone --quiet "$url" "$work/src"
cd "$work/src"
[ "$(git rev-parse "$tag^{commit}")" = "$commit" ] || { echo "tag $tag does not resolve to the pinned commit $commit" >&2; exit 1; }
git checkout --quiet --detach "$commit"
export GIT_AUTHOR_NAME=Shadowless GIT_AUTHOR_EMAIL=engine@shadowless.invalid GIT_COMMITTER_NAME=Shadowless GIT_COMMITTER_EMAIL=engine@shadowless.invalid
# Fixed time (the pinned upstream commit's) for the source tarball.
GIT_COMMITTER_DATE=$(git log -1 --format=%cI "$commit"); export GIT_COMMITTER_DATE
git am --quiet "$here"/patches/*.patch
tree=$(git rev-parse HEAD^{tree}); echo "patched tree: $tree"
# Archive the tree (not the commit, whose id embeds git am's current author time) with a fixed mtime: reproducible.
[ -z "$tarball" ] || git archive --mtime="$GIT_COMMITTER_DATE" --prefix=shadowless-gsr-"$tag"/ -o "$tarball" "$tree"
if [ "$build" = 1 ]; then
  repo_root=$(cd -- "$here/../.." && pwd)
  if [ -z "${SHADOWLESS_DFN_DIR:-}" ]; then
    RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}" cargo build --release --manifest-path "$repo_root/Cargo.toml" -p shadowless-dfn
    SHADOWLESS_DFN_DIR="$repo_root/target/release"
  fi
  meson setup "$work/build" . --buildtype=release -Dcapabilities=false -Dsystemd=false -Dnvidia_suspend_fix=false -Dshadowless_dfn_dir="$SHADOWLESS_DFN_DIR"
  meson compile -C "$work/build" gpu-screen-recorder gsr-kms-server
  strip --strip-all "$work/build/gpu-screen-recorder"
  sha256sum "$work/build/gpu-screen-recorder" "$work/build/gsr-kms-server"
  # Which source this binary was built from, for the release record (tools/release/linux/build-release.sh).
  { echo "upstream: $url $tag $commit"; echo "patches: $(cat "$here"/patches/*.patch | sha256sum | cut -d' ' -f1)"
    echo "tree: $tree"; echo "binary: $(sha256sum "$work/build/gpu-screen-recorder" | cut -d' ' -f1)"
    [ -z "$tarball" ] || echo "source: $(sha256sum "$tarball" | cut -d' ' -f1)"
    echo "built: $(date -u +%FT%TZ) $(cc --version | head -1)"; } > "$work/ENGINE-BUILD.txt"
fi
echo "source: $work/src  build: $work/build"
echo "tests:  SHADOWLESS_GSR_SRC=$work/src python3 -m unittest discover -s $here/tests"
