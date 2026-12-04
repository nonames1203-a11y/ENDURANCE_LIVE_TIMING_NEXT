# GitHub Actions runner allocation blocker

Observed on 2026-12-04 for PR #16 (`feat/api-lap-panel-compatibility`).

## Evidence

- Workflow run: `47258622566` (attempt 1, head `66be20bb34ca7b761afbb1ece5ebf166b774829c`).
- All four jobs were marked failed approximately two seconds after creation.
- Every job reports `runner_id: 0`, empty `runner_name`, and `steps: []`.
- Job logs are unavailable (`logs_url: null`); the connector log retrieval returned `404 BlobNotFound`.
- The jobs did not reach checkout, toolchain setup, formatting, linting, tests, or build.

## Interpretation

This is consistent with a runner allocation / Actions service / repository Actions availability failure, not evidence of a Rust, Python, TypeScript or PowerShell test failure. The exact cause is not established by the available job metadata.

## Operator checks in GitHub

1. Open **Settings → Actions → General** and confirm Actions are enabled for the repository.
2. Check **Billing and plans → Actions** for private-repository minutes/budget limits.
3. Check GitHub Status for Actions incidents at the time of the run.
4. Open the workflow run and confirm jobs still have no runner assignment or steps.
5. Once Actions is available, re-run the latest commit and require all four jobs to complete with actual steps and logs.

Do not bypass branch protection, mark checks successful manually, or merge a failed run. If hosted runner access is unavailable, run the exact CI commands in a clean local environment and attach reproducible output, but retain the GitHub check as pending until the repository's required check policy is satisfied.

## Repeated confirmation

The same failure pattern also occurred on the parity/simulator branch:
- PR #17 workflow run `47259338770` (2026-12-04): all four jobs failed with `runner_id: 0`, zero steps.
- Push workflow run `47259304356`: same result across all four jobs.
- PR #16's latest observed push run `47259461486`: same result across all four jobs.

The failure is therefore reproducible across independent commits and branches. It still does not identify whether the root cause is repository Actions configuration, billing/quota, or a GitHub-hosted runner service incident.
