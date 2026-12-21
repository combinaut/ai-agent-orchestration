# Agent Orchestration Kit

`orch` is a Rust CLI for coordinating agent sessions in Herdr. It installs shared skills and hooks, checks shell commands, and runs watchers for workers, GitHub and updates. The Coordinator routes work to architects. Architects own their projects and direct workers in separate panes and worktrees.

## Install

Install from the Homebrew tap and run setup.

```sh
brew install combinaut/tap/orch
orch setup
```

Or download and run the release installer. It verifies the platform binary, installs it in `~/.local/bin`, and runs `orch setup`.

```sh
curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh -o /tmp/orch-get.sh
bash /tmp/orch-get.sh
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
