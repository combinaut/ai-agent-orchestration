---
applyTo: ".github/workflows/pr-title.yml, .github/workflows/release-please.yml, release-please-config.json, CHANGELOG.md"
paths:
  - ".github/workflows/pr-title.yml"
  - ".github/workflows/release-please.yml"
  - "release-please-config.json"
  - "CHANGELOG.md"
trigger: model_decision
description: "Read this orch guide on git and pull requests before working on .github/workflows/pr-title.yml, .github/workflows/release-please.yml, release-please-config.json, CHANGELOG.md."
---

# Git and pull requests

- Sign commits on a feature branch and target `main` through a PR. Never push directly to `main` or `master`. Keep shared history intact and leave the shared stash untouched in linked worktrees.
- Use a Conventional Commit title such as `fix(guard): deny unreadable script input`. The [title workflow](../.github/workflows/pr-title.yml) also checks the commit on a single-commit PR.
- Keep AI attribution and co-author trailers out of commit messages, PR titles and bodies. End Codex-authored GitHub comments, reviews and replies with the exact line `*(Generated using Codex)*`.
- Describe observable changes and checks run. Leave release version bumps and changelog generation to Release Please.
