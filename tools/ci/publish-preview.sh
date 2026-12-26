#!/usr/bin/env bash
# Read-only preview of what `git push <remote> <branch>` would publish. Pushes nothing. usage: publish-preview.sh [remote] [branch]
set -eu   # no pipefail: head/grep pipes must not abort the report
remote="${1:-shadowless}"; branch="${2:-$(git branch --show-current)}"
git fetch "$remote" --quiet || echo "(fetch failed: preview based on last known remote refs)"
echo "== target =="; git remote get-url "$remote" | sed -E 's#(https://)[^@/]+@#\1***@#'
gh repo view --json nameWithOwner,visibility,defaultBranchRef --jq '"repo: \(.nameWithOwner)  visibility: \(.visibility)  default branch: \(.defaultBranchRef.name)"' 2>/dev/null || echo "(gh unavailable)"
echo "remote branch $remote/$branch exists: $(git rev-parse --verify -q "$remote/$branch" >/dev/null && echo yes || echo "no - would be CREATED")"
new="$(git rev-list "$branch" --not --remotes="$remote" | wc -l)"
echo "== new commits not on ANY remote branch: $new =="; git log --oneline "$branch" --not --remotes="$remote" | head -60
echo "== authors of new commits =="; git log --format='%an <%ae>' "$branch" --not --remotes="$remote" | sort | uniq -c
echo "== new objects =="; git rev-list --objects "$branch" --not --remotes="$remote" | git cat-file --batch-check='%(objecttype) %(objectsize) %(rest)' |
  awk '$1=="blob"{n++; s+=$2; if($2>500000) print "  >500KB:", $3, $2} END{printf "  blobs: %d, total %.2f MB\n", n, s/1048576}'
echo "== files added/changed vs remote (top-level areas) =="; git diff --name-only "$(git merge-base "$branch" "$remote/windows")" "$branch" | cut -d/ -f1-2 | sort | uniq -c | sort -rn | head -15
echo "== secrets scan (repo tool, full history) =="; python3 tools/check_secrets.py --history | tail -1
echo "== personal-data grep in NEW blobs (home paths, emails) =="
git rev-list --objects "$branch" --not --remotes="$remote" | git cat-file --batch-check='%(objecttype) %(objectname) %(rest)' | awk '$1=="blob"{print $2" "$3}' |
  while read -r h f; do git cat-file -p "$h" | grep -IqE "/home/[a-z]+|[A-Za-z0-9._-]+@(gmail|outlook|hotmail)\.com" && echo "  $f"; done | sort -u | head -20
echo "== workflows that WILL run on push to $branch =="
grep -lE "dev/0\.4\.0-unified|ci/unified" .github/workflows/*.yml 2>/dev/null | sed 's/^/  /'
echo "== artifacts/logs: public repo => logs and artifacts are readable by anyone; unified-ci uploads nothing unless dispatched with package=true =="
