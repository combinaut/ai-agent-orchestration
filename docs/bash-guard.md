# Bash guard

`orch guard` reads the hook's JSON event from standard input and checks the shell command in its working directory. Setup registers the full path to the installed launcher for Claude, Codex and Gemini. [Review and trust the hook in Codex](installer.md#2-set-up). The guard enforces protected branch and process rules, and checks commands that download and run scripts. The Claude hook can ask for approval. The Codex hook uses `orch guard --codex` and denies requests that need confirmation. The agy adapter uses `orch guard --agy`.

The guard scans up to 1 MiB per shell script and shares that budget across scripts in one command. Each script can contain up to 512 `<<` sequences, including here documents. It checks the five-second deadline before scanning each script. Split large scripts or run them separately if the guard reports a size or budget error.

## tmux

The guard checks text in a single tmux send-keys call and skips commands passed to new-session, new-window, split-window or run-shell, chains separated by \; and text split across calls.

## Push after switching branches

The guard blocks a bare push or a push of `HEAD` or `@` when the last `git checkout` or `git switch` in the same command names only `main` or `master`, optionally with `-q` or `--quiet`. A directory change ends this check, and the guard does not follow other ways to change branches within a command.

## Claude Code hook failures

On Claude Code 2.1.295 or later, setup sets `onFailure: "block"` for its exact `Bash` hook when the setting is absent. If the guard fails to start, crashes, or times out, Claude Code blocks the Bash call. Older or undetected Claude Code and an explicit `onFailure: "continue"` can let the call proceed after a guard failure. Setup reports these conditions and preserves explicit hook settings. It also warns when a guard hook that matches Bash through a pattern such as `^Bash$`, `*`, or `Bash|Read` has no `onFailure` setting. Claude Code can proceed after a guard failure in that case. Set `onFailure` to `"block"` on the guard hook to block calls when it fails. [Claude Code hook failure handling](https://code.claude.com/docs/en/hooks#block-the-action-when-a-hook-fails)

If a broken guard blocks every Bash call, use a separate terminal to run `command -v orch` and `orch --version`. Repair the installation if the binary is missing or fails to run. Check the guard command and its `ORCH_CONFIG` path in `~/.claude/settings.json`, then run `orch setup` to refresh the hook. Open a new Claude Code session and try a harmless Bash command such as `pwd`.

## Large repositories

Set `guard.big_repo` in `.orchestration.toml` when broad Git object reads are costly.

```toml
[guard]
big_repo = true
```

Use directory-scoped `rg` for searches. Use `git show <ref>:<path>` to read a file on another ref. See [settings](settings.md) for repository and personal configuration.
