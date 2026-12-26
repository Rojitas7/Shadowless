# Private Windows CI for Shadowless 0.4.0

Create an **empty private** GitHub repository named `Zefth051/Shadowless-Windows-CI`. Leave Actions enabled and keep access limited to testers. Use an authenticated account with repository write access and Git credentials that can update workflow files. A fine-grained token needs Contents and Workflows write for the push, Actions write for dispatch, and Actions read to download. The workflow itself uses `contents: read`. [GitHub token permissions](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens)

The push script uses Bash, Git, GitHub CLI, and Python 3 with PyYAML. Run these commands from the development checkout after the integrator commits the changes.

```bash
git remote add shadowless-private https://github.com/Zefth051/Shadowless-Windows-CI.git
bash tools/ci/push-ci.sh rel/0.4.0-preview shadowless-private
```

Check that `ci/0.4.0-unified` is the private repository's default branch. GitHub requires the workflow on the default branch for manual dispatch. If the pinned FFmpeg download is unavailable, set the repository Actions variable `SHADOWLESS_FFMPEG_URL` to a runner-accessible copy of the exact shared archive from `tools/deps/ffmpeg.lock.json`. The build verifies its SHA-256. [GitHub workflow dispatch](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)

```bash
repo=Zefth051/Shadowless-Windows-CI
gh workflow run unified-ci.yml --repo "$repo" --ref ci/0.4.0-unified \
  -f release_package=true -f windows_smoke=true
gh run list --repo "$repo" --workflow unified-ci.yml --event workflow_dispatch
gh run download RUN_ID --repo "$repo" --pattern 'Shadowless-0.4.0-windows-test-*'
```

Omit `windows_smoke` for packaging only. The optional Windows Server 2022 smoke checks install, launch, native IPC, quit and uninstall without GPU capture. The artifact contains the Setup executable, portable ZIP, and SHA-256 checksums and expires after three days. Repository readers can download it. The allow-listed CI snapshot, logs, and artifacts stay in the private repository. The workflow creates no releases or tags, and the package builds with public updates disabled. [GitHub artifact downloads](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/download-workflow-artifacts)

## Actions cost

GitHub Free includes **$12/month** of compute and **500 MB** of storage shared with GitHub Packages. Standard private Windows x64 costs **$0.010/min** versus **$0.006/min** for standard 2-core Linux x64. Under current rate-based billing, that is an effective **1.67×** Windows multiplier and about **1,200 Windows minutes** if the entire Free compute allowance is spent on Windows. Each job rounds up to a whole minute. Artifact storage accrues hourly and costs **$0.25/GB-month** beyond the allowance. [GitHub included usage](https://docs.github.com/en/billing/reference/product-usage-included), [runner rates](https://docs.github.com/en/billing/reference/actions-runner-pricing), [Actions storage billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)

## State (2026-12-12)
- Created `Zefth051/Shadowless-Windows-CI` private from the start (`gh repo create --private`, owner-authorised); `gh repo view` = PRIVATE before the first push. Wiki and issues off.
- Repo Actions settings: default `GITHUB_TOKEN` permissions read-only, Actions cannot approve PRs, artifact/log retention 3 days. Billing untouched (no payment method, no overage).
- Default branch `ci/0.4.0-unified`, first mirror ed9a61a pushed by `push-ci.sh rel/0.4.0-preview shadowless-private` (audit: 0 blockers, 16 private-target warnings).
- The private mirror drops `.github/dependabot.yml` (its first run opened PR #1, closed unmerged).
