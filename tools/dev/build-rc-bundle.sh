#!/usr/bin/env bash
# Private release-candidate bundle (Linux): wraps build-dev-linux.sh and adds REVISION, MANIFEST.txt, TESTING.md.
# Refuses a dirty tree so the label, REVISION and the binaries describe exactly one commit. Installs nothing.
# usage: tools/dev/build-rc-bundle.sh <outdir>      e.g. ~/.local/share/shadowless-dev-bundle-0.4.0-rc8  (must not exist)
set -eu
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"
root="$(git rev-parse --show-toplevel)"; cd "$root"
out="${1:?usage: build-rc-bundle.sh <outdir>}"
[ ! -e "$out" ] || { echo "refusing to touch existing $out" >&2; exit 2; }
[ -z "$(git status --porcelain)" ] || { echo "working tree is dirty: commit first" >&2; git status --short | head >&2; exit 3; }
rev="$(git rev-parse HEAD)"
tools/dev/build-dev-linux.sh "$out" >/dev/null
echo "$rev" > "$out/REVISION"
cp docs/migration/RC8_PHYSICAL_VALIDATION.md "$out/TESTING.md"
{
  echo "Shadowless 0.4.0-rc8 private bundle (NOT a release)"
  echo "revision:  $rev ($(git rev-parse --abbrev-ref HEAD))"
  echo "tree:      clean at build time"
  echo "built:     $(date -u +%Y-%m-%dT%H:%M:%SZ) by $(rustc --version)"
  echo "profile:   release, features: app=layer, core=default (mock backend unless 'up --gsr')"
  echo "runtime:   libmpv + Wayland session; GSR only with 'up --gsr'. Shared state with other dev bundles: see TESTING.md"
  echo "label:     $(grep -a -o 'v0\.4\.0-rc8 · [0-9a-f]*+*' "$out/shadowless-app" | head -1)"
  echo "ldd missing libs (app/core/overlay):"
  for b in shadowless-app shadowless-core shadowless-overlay; do echo "  $b: $(ldd "$out/$b" 2>&1 | grep -c 'not found') not found"; done
} > "$out/MANIFEST.txt"
(cd "$out" && sha256sum shadowless-app shadowless-core shadowless-overlay shadowless-input-setup shadowless-dev.sh game-catalog.json README.txt REVISION MANIFEST.txt TESTING.md > SHA256SUMS && sha256sum -c SHA256SUMS >/dev/null)
echo "bundle: $out"; cat "$out/MANIFEST.txt"
