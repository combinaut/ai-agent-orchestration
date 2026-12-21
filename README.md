# Agent Orchestration Kit

Run a team of AI coding agents from your terminal.

With `orch`, an architect plans the work and dispatches Claude, Codex, or Gemini workers to separate Herdr panes. A guard blocks risky shell commands. Watchers bring you pull request updates, CI results, and worker alerts. You can check usage and manage settings in one place.

## Install

Install from the Homebrew tap and run setup.

```sh
brew install combinaut/tap/orch
orch setup
```

Or download and run the release installer. It verifies the platform binary, installs it in `~/.local/bin`, and runs `orch setup`.

```sh
/bin/bash -c "$(curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh)"
```

See the [setup guide](docs/installer.md) for requirements and recovery. Run `orch --help` for the command list.

| Command | Use |
| --- | --- |
| `orch setup plan` | Preview setup changes. |
| `orch doctor` | Check the installation. |
| `orch settings` | Print resolved settings. |
| `orch popup settings` | Edit settings in a terminal. |
| `orch agents` | List agents, owners and roles. |
| `orch todo` | Review and answer [to-do items](docs/todo.md) in a terminal. |
| `orch open-work workspaces` | Print Herdr workspace and pane data. |
| `orch slot list` | Inspect work admitted to the shared heavy-job slots. |
| `orch update check` | Check for an available release. |
| `orch update apply` | Apply an available release and refresh skills and hooks. |

Run `orch setup` to configure the agent tools you use. Haiku is a Claude tier for low-risk, well-specified work. See [workers](docs/workers.md) for dispatch and ownership.

## Guides

- [Settings](docs/settings.md), [Bash guard](docs/bash-guard.md) and [watchers](docs/watchers.md)
- [Updating](docs/updater.md), [CI and releases](docs/ci.md) and [contributing](docs/contributing.md)
- [Architecture and component guides](docs/architecture.md)
