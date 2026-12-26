# Install and set up orch

The release provides native binaries for Macs with Apple silicon and Linux on ARM64 or x86_64. The Linux binaries use GNU libc and system SQLite. Setup needs Git, `curl` and `jq`. GitHub features also need an authenticated GitHub CLI. For Herdr integration, use Herdr 0.9 or newer. The Herdr sidebar needs 0.9.5 or newer.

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

[`get.sh`](../get.sh) verifies the release binary against its SHA-256 file and installs it at `~/.local/bin/orch`. If another program already uses that path, the installer saves it and prints the backup path. Later upgrades keep that copy. The installer rotates one backup for binaries it can identify as kit installs. It uses `~/.local/bin/orch.previous` or a numbered name when that path is occupied. Reinstalling the same binary leaves existing backups alone. If the installer prints an `export PATH` command, run it in your terminal and add it to your shell profile for future sessions.

## 2. Set up

After either installation, start the wizard.

```sh
orch setup
```

Use Tab to select a tool and Space to toggle it, or click its checkbox. Setup skips model questions for missing tools and shows their install commands at the end. Press Enter to accept each answer. At the plan, press Enter to install. Before installation, press Esc and then Enter to stop, or press Esc again to continue. During installation, Esc stops setup immediately. Ctrl+C stops setup at either stage. A cancelled setup exits with a nonzero status. When moving data from `~/.claude`, setup shows the dated backup folder in the plan and on the completion screen. After installation, press Enter to start Herdr and your Coordinator. Press Esc to quit and [start working](#3-start-working) later.

| Command | Use |
| --- | --- |
| `orch setup` | Configure the kit, install shared skills and hooks, and apply the selected integrations. |
| `orch setup plan --source .` | Preview using the current checkout as the source for first-install files. |
| `orch setup --print-repo-path` | Show where the kit checkout will live. |
| `orch setup --links-only` | Synchronize links and shared rules. |
| `orch uninstall` | Review installed items and confirm removal. Your data stays in `~/.orch` unless you choose to delete it. |
| `orch uninstall --yes` | Remove recorded integrations and the directly installed binary without prompting. Add `--delete-data` to delete `~/.orch` and its backups. |
| `orch doctor --json` | Print installation checks as JSON. |

For Claude Code, setup registers the `SessionStart` update check, the `PreToolUse` `Bash` guard hook, hooks for questions and resumed sessions, and the status line in `~/.claude/settings.json`. If Claude settings or the managed Codex rules markers are invalid, setup stops before installing anything. Fix the named file and rerun setup.

The Claude, Codex and Gemini Bash guards use the full path to the installed launcher, so they work even when its directory is missing from PATH. Homebrew installs use the stable link in the Homebrew prefix.

When Codex is selected, setup adds `orch guard --codex` to `$CODEX_HOME/hooks.json` (default `~/.codex/hooks.json`). Open `/hooks` in Codex, review the Bash guard and trust it. Codex skips new or changed hooks until you trust them. Hooks are enabled by default. If you disabled them, set `features.hooks = true` in the Codex configuration to use the guard. Setup also replaces obsolete Python guard hooks (`guard-bash.py` and `guard-bash-agy.py`) in Claude, Codex, and Gemini hook files with `orch guard`.

When you select Herdr, setup also installs its hooks for the tools you choose so Claude architects can hand over and Codex workers can get a warning when their context fills.

When moving existing data from `~/.claude` to `~/.orch`, Herdr and live Claude sessions can stay open. Setup pauses active watcher services, waits up to three seconds for an active heavy-slot writer to finish before asking you to pause it, leaves compatibility symlinks at the old paths, and keeps or merges newer live runtime files (such as usage cache, panel state, and sidebar order) while archiving displaced copies in the dated backup folder.

Setup supports a symlinked `~/.claude` directory. If setup stops during a move, it reports whether data migration finished, tries to restart paused watchers when migration did not finish, and keeps the backup so you can run `orch setup` again to continue (and check watchers with `orch doctor`). If you edit a shared file during setup, setup keeps your edit and stops; check the reported path before retrying. Cancellation also stops rollback if it would overwrite your edit.

Uninstall removes recorded hooks from each Claude profile you configured, removes `orch guard --codex` from `$CODEX_HOME/hooks.json`, and prunes the managed guard entry from Gemini’s `hooks.json` without dropping unrelated hooks. It keeps your settings and personal instructions, including symlink targets, and skips modified files or replaced links. If Herdr cannot unlink the kit plugins, uninstall prints a command to run after starting Herdr. If some kit links remain because a parent path changed, uninstall keeps the installation record and data so you can restore the path and rerun `orch uninstall`. `--delete-data` only deletes `~/.orch` and refuses a custom `ORCH_HOME` directory.

Uninstall restores the original Claude settings formatting when the remaining settings match the setup backup and may reformat JSON when you have edited those settings. Uninstall can also reformat `~/.codex/hooks.json` and leave a final newline in `~/.claude/CLAUDE.md`.

Herdr’s Codex integration enables `hooks = true` under `[features]` in `~/.codex/config.toml`, and uninstall leaves that setting in place.

For a Homebrew installation, remove the binary with `brew uninstall orch` after running `orch uninstall`.

See [settings](settings.md) for the configuration file and [the updater](updater.md) for later releases.

## 3. Start working

```sh
orch start
```

This opens Herdr and focuses the Coordinator. If Claude Code needs a login, run `claude auth login` and retry. To start manually, open `herdr`, run `claude` in a pane and type `/coordinate`. Then [give the Coordinator a goal](../README.md#3-start-working).
