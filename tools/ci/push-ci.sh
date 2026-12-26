#!/usr/bin/env bash
# Regenerate the sanitized mirror, audit it, and push ONLY if the audit has 0 blockers. Never force, never tags, only ci/0.4.0-unified.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(git -C "$here" rev-parse --show-toplevel)"
cd "$root"
if (( $# > 2 )); then
  echo "Usage: push-ci.sh [source-ref=dev/0.4.0-unified] [target-remote=shadowless]" >&2
  exit 2
fi
source="$(git rev-parse --verify --end-of-options "${1:-dev/0.4.0-unified}^{commit}")"
target="${2:-shadowless}"
branch=ci/0.4.0-unified
wt="$(dirname "$root")/ci-mirror"
audit_dev="$source"
audit_flags=()

verify_private() {
  local private
  if ! private="$(GH_HOST=github.com gh repo view "$repo" --json visibility,isPrivate \
      --jq '.visibility == "PRIVATE" and .isPrivate == true')" || [[ "$private" != true ]]; then
    echo "ABORT: GitHub did not confirm $repo is PRIVATE." >&2
    exit 1
  fi
}

if [[ "$target" != shadowless ]]; then
  url="$(git remote get-url --push --all -- "$target")"
  if [[ "$url" =~ ^(https://github\.com/|git@github\.com:)([A-Za-z0-9-]+/[A-Za-z0-9_.-]+)$ ]]; then
    repo="${BASH_REMATCH[2]%.git}"
  else
    echo "ABORT: the private remote must have one GitHub.com HTTPS or SSH push URL." >&2
    exit 1
  fi
  verify_private
  wt="$(mktemp -d)"
  trap 'rm -rf -- "$wt"' EXIT
  git -C "$wt" init -q
  # The verified push URL is also the source of the previous private CI tip.
  git -C "$wt" remote add ci-target "$url"
  if [[ "$(git -C "$wt" remote get-url --push --all ci-target)" != "$url" ||
        "$(git -C "$wt" remote get-url --all ci-target)" != "$url" ]]; then
    echo "ABORT: Git rewrites the verified private URL in the mirror." >&2
    exit 1
  fi
  bash "$here/make-ci-branch.sh" "$source" shadowless "" "$wt"
  target=ci-target
  audit_dev=refs/ci-source
  audit_flags+=(--private-target)
else
  bash "$here/make-ci-branch.sh" "$source"
fi

revision="$(git -C "$wt" rev-parse HEAD)"
RUSTUP_TOOLCHAIN=stable python3 -I "$here/audit_publish.py" --dev "$audit_dev" "${audit_flags[@]}" "$wt" |
  grep -E '^BLOCKER:|^WARN:.*unreleased-security wording|^SUMMARY:'
if [[ "$target" == ci-target ]]; then
  [[ "$(git -C "$wt" remote get-url --push --all "$target")" == "$url" ]] || {
    echo "ABORT: the private push URL changed during the audit." >&2
    exit 1
  }
  verify_private
fi
git -C "$wt" -c http.followRedirects=false push --no-force --no-tags --no-follow-tags "$target" "$revision:refs/heads/$branch"
