# Working on orch

Start every task with the kit guidelines for all paths (`**`).

@.ai/guidelines.md

If imports are unavailable, open [.ai/guidelines.md](.ai/guidelines.md) yourself. Before editing or reviewing a file, read every matching guide below. Paths start at the repository root.

- [Rust](.ai/rust.md) for `src/**/*.rs`, `tests/**/*.rs`, `Cargo.toml`, `Cargo.lock`, `clippy.toml`, `deny.toml`, `.cargo/**`.
- [Testing](.ai/testing.md) for `tests/**`, `src/**/*.rs`, `chrome/pr-tabs/test/**`.
- [Shell guard](.ai/guard.md) for `src/cli/guard.rs`, `src/cli/guard/**`, `src/domain/guard/**`, `src/external/guard/**`, `tests/guard*.rs`, `tests/guard/**`, `docs/bash-guard.md`.
- [Setup and updates](.ai/setup.md) for `get.sh`, `src/cli/setup*.rs`, `src/cli/setup/**`, `src/cli/update.rs`, `src/domain/setup/**`, `src/domain/update/**`, `src/external/setup/**`, `src/external/update/**`, `src/tui/setup/**`, `src/tui/update/**`, `tests/setup*.rs`, `tests/update.rs`.
- [CI and releases](.ai/ci-release.md) for `.github/**`, `mise.rust.toml`, `.cargo/**`, `get.sh`, `release-please-config.json`, `.release-please-manifest.json`, `docs/ci.md`.
- [Code comments](.ai/code-comments.md) for `**/*.rs`, `**/*.ts`, `**/*.sh`, `.github/**/*.yml`, `**/*.toml`.
- [Git and pull requests](.ai/git-and-prs.md) for `.github/workflows/pr-title.yml`, `.github/workflows/release-please.yml`, `release-please-config.json`, `CHANGELOG.md`.
- [Documentation](.ai/docs.md) for `README.md`, `docs/**`, `skills/**`, `.ai/**`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`.

For commits and PRs, always read the Git guide regardless of changed paths.

## Personal instructions

Use git-ignored `.claude/rules/local.md` for Claude or `AGENTS.override.md` for Codex. The Codex override replaces this file, so explicitly instruct Codex to read `AGENTS.md` too.
