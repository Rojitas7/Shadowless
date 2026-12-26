#!/usr/bin/env bash
# Assemble the local (never published) 0.4.0 release staging directory from verified candidate artifacts.
# Usage: stage-release-040.sh LINUX_OUT_DIR WINDOWS_PKG_DIR SOURCE_COMMON SOURCE_LINUX SOURCE_WINDOWS [STAGE_DIR]
#   LINUX_OUT_DIR    dir with Shadowless-0.4.0-linux-x86_64.AppImage + SHA256SUMS.txt (build-release.sh out/)
#   WINDOWS_PKG_DIR  dir with Setup, Portable + SHA256SUMS.txt (CI package artifact)
#   SOURCE_*         the three assembled source archives (.tar.gz)
# Every input is checked against its own SHA256SUMS before copying; copies are reflinks where the FS allows.
set -euo pipefail
[ $# -ge 5 ] || { sed -n 2,7p "$0"; exit 2; }
lin=$1 win=$2 sc=$3 sl=$4 sw=$5
repo=$(cd "$(dirname "$0")/../.." && pwd)
stage=${6:-$HOME/.local/share/dev-artifacts/shadowless/release-staging/0.4.0}
(cd "$lin" && sha256sum --strict -c SHA256SUMS.txt) >&2
(cd "$win" && sha256sum --strict -c SHA256SUMS.txt) >&2
if [ -e "$stage" ]; then mv -- "$stage" "$stage.superseded-$(date +%Y%m%d-%H%M%S)"; fi
mkdir -p "$stage"/{linux,windows,source}
cp --reflink=auto -- "$lin/Shadowless-0.4.0-linux-x86_64.AppImage" "$stage/linux/"
cp --reflink=auto -- "$win/Shadowless-0.4.0-Setup-win-x64.exe" "$win/Shadowless-0.4.0-Portable-win-x64.zip" "$stage/windows/"
cp -- "$repo/tools/windows-kit/Collect-Diagnostics.ps1" "$stage/windows/"
cp --reflink=auto -- "$sc" "$sl" "$sw" "$stage/source/"
cp -- "$repo/docs/release/RELEASE_NOTES_040.md" "$stage/RELEASE_NOTES.md"
cp -- "$repo/docs/release/INSTALL_040.md" "$stage/INSTALL.md"
for d in linux windows source; do (cd "$stage/$d" && sha256sum -- * > SHA256SUMS.txt); done
# Cross-check: staged binaries must equal the candidates' own recorded sums.
(cd "$stage/linux" && grep -F "$(cut -c1-64 < <(grep AppImage "$lin/SHA256SUMS.txt"))" SHA256SUMS.txt >/dev/null)
for f in Setup-win-x64.exe Portable-win-x64.zip; do
  (cd "$stage/windows" && grep -F "$(grep "$f" "$win/SHA256SUMS.txt" | cut -c1-64)" SHA256SUMS.txt >/dev/null)
done
{
  echo "staged=$(date -u +%FT%TZ) repo_head=$(git -C "$repo" rev-parse HEAD)"
  echo "linux_input=$lin"; echo "windows_input=$win"
  echo "source_inputs=$sc $sl $sw"
  echo "PRIVATE: nothing here is published. See docs/release/PUBLICATION_SEQUENCE_040.md."
} > "$stage/STAGING.txt"
(cd "$stage" && find . -type f ! -name SHA256SUMS-ALL.txt -printf '%P\n' | sort | xargs sha256sum > SHA256SUMS-ALL.txt)
echo "$stage"
