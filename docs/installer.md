# Install and set up orch

The release provides native binaries for macOS and Linux on ARM64 and x86_64. The Linux binaries use GNU libc and system SQLite. Setup needs Git, `curl` and `jq`. GitHub features also need an authenticated GitHub CLI. For Herdr integration, use Herdr 0.9 or newer. The Herdr sidebar needs 0.9.5 or newer.

## 1. Install

```sh
brew install combinaut/tap/orch
```

No Homebrew? Install from [GitHub Pages](https://orch.combinaut.com/install).

```sh
curl -fsSL https://orch.combinaut.com/install | bash
```

If the Pages URL is unavailable, use the raw installer from GitHub.

```sh
/bin/bash -c "$(curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh)"
```

[`get.sh`](../get.sh) verifies the release binary against its SHA-256 file and installs it at `~/.local/bin/orch`. If the installer prints an `export PATH` command, run it in your terminal and add it to your shell profile for future sessions.

## 2. Set up

After either installation, start the wizard.

```sh
orch setup
```

Use Tab to select a tool and Space to toggle it, or click its checkbox. Press Enter to accept each answer. At the plan, press Enter to install. Before or during installation, press Esc and then Enter to stop and roll back. Press Esc again to continue. When moving data from `~/.claude`, setup shows the dated backup folder in the plan and on the completion screen. After installation, Enter runs `orch start`. Esc exits so you can sign in and [start working](#3-start-working).

| Command | Use |
| --- | --- |
| `orch setup` | Configure the kit, install shared skills and hooks, and apply the selected integrations. |
| `orch setup plan --source .` | Preview using the current checkout as the source for first-install files. |
| `orch setup --print-repo-path` | Show where the kit checkout will live. |
| `orch setup --links-only` | Synchronize links and shared rules. |
| `orch uninstall` | Review installed items and confirm removal. Your data stays in `~/.orch` unless you choose to delete it. |
| `orch uninstall --yes` | Remove recorded integrations and the directly installed binary without prompting. Add `--delete-data` to delete `~/.orch` and its backups. |
| `orch doctor --json` | Print installation checks as JSON. |

For Claude Code, setup registers the `SessionStart` update check, the `PreToolUse` `Bash` guard hook, and the status line in `~/.claude/settings.json`. If Claude settings or the managed Codex rules markers are invalid, setup stops before installing anything. Fix the named file and rerun setup.

When Codex is selected, setup adds `orch guard --codex` to `$CODEX_HOME/hooks.json` (default `~/.codex/hooks.json`). Open `/hooks` in Codex, review the Bash guard and trust it. Codex skips new or changed hooks until you trust them. Hooks are enabled by default. If you disabled them, set `features.hooks = true` in the Codex configuration to use the guard.

When you select Herdr, setup also installs its hooks for the tools you choose so Claude architects can hand over and Codex workers can get a warning when their context fills.

Setup supports a symlinked `~/.claude` directory. If setup stops during a move, keep the backup and run `orch setup` again to continue. If you edit a shared file during setup, check the reported path before retrying. Cancellation stops rollback if it would overwrite your edit.

Uninstall removes recorded hooks from each Claude profile you configured. It keeps your settings and personal instructions, including symlink targets. If Herdr is closed, uninstall lists any plugins it could not unlink and continues with the other items.

For a Homebrew installation, remove the binary with `brew uninstall orch` after running `orch uninstall`.

See [settings](settings.md) for the configuration file and [the updater](updater.md) for later releases.

## 3. Start working

```sh
orch start
```

This opens Herdr and focuses the Coordinator. If Claude Code needs a login, run `claude auth login` and retry. To start manually, open `herdr`, run `claude` in a pane and type `/coordinate`. Then [give the Coordinator a goal](../README.md#3-start-working).
