---
applyTo: "**"
paths:
  - "**"
trigger: model_decision
description: "Read this orch guide on kit guidelines before working on **."
---

# Kit guidelines

`orch` is one Rust binary for coordinating agents in Herdr. The Coordinator manages the queue. Architects supervise workers in separate panes and worktrees. See [architecture](../docs/architecture.md).

- Put command parsing and exit handling in `src/cli/`, terminal screens in `src/tui/` and polling loops in `src/watchers/`.
- Put decisions in a named area of `src/domain/`. Pass in facts and time. Keep file access, subprocesses and other integrations in `src/external/`.
- Keep the Chrome extension in `chrome/pr-tabs/`. Its native host is part of the Rust binary.
- Before replacing a tool, show the user a table of each feature, its replacement and verification status. Include icons, marks, counts and settings. Keep the working tool in place until parity unless the user approves a specific omission.
- Preserve public inputs and outputs, including exit codes, stream selection, file formats and hook JSON. Deliver live messages through the recipient's native channel. Never inject text or Enter into a live composer.

## Local checks

Use the tools pinned in [mise.rust.toml](../mise.rust.toml). Reserve a heavy slot for builds and suites. Tests use fresh temporary homes and fakes. Never target the real home, launchd, systemd or Herdr.

```sh
export MISE_ENV=rust
mise run format
mise run lint
mise run deny
heavy-slot take orch-tests -- mise run test
```

Read [testing](testing.md) before running tests and [Git and pull requests](git-and-prs.md) before committing or opening a PR.
