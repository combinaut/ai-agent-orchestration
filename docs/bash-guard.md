# Bash guard

`orch guard` reads the hook's JSON event from standard input and checks the shell command in its working directory. Setup registers the full path to the installed launcher for Claude, Codex and Gemini. [Review and trust the hook in Codex](installer.md#2-set-up). The guard enforces protected branch and process rules, and checks commands that download and run scripts. The Claude hook can ask for approval. The Codex hook uses `orch guard --codex` and denies requests that need confirmation. The agy adapter uses `orch guard --agy`.

The guard scans up to 1 MiB per shell script and shares that budget across scripts in one command. Each script can contain up to 512 `<<` sequences, including here documents. It checks the five-second deadline before scanning each script. Split large scripts or run them separately if the guard reports a size or budget error.

## tmux

The guard checks text in a single tmux send-keys call and skips commands passed to new-session, new-window, split-window or run-shell, chains separated by \; and text split across calls.

## Push after switching branches

Use `&&` between a branch switch, intermediate commands and the push. For example, `git switch -c fix/q && git commit -m x && git push -u origin HEAD` pushes the new branch. If the command starts on `main` or `master`, a semicolon or a separate line after the switch cannot establish that it succeeded.

If a switch chain ends with `|| exit 1` or a wrapper such as `timeout` runs the push, the guard can block a push after a switch from `main` or `master`. Name the feature branch in the push with `git push -u origin <branch>`.

On `main` or `master`, the guard treats `git checkout <word>` as a branch change only if a local or remote-tracking branch with that name already exists. If a fetch in the same command brings in the branch, run the push as a separate command.

After a switch, the guard cannot follow `cd -`, `cd "$(...)"`, a `cd` into a folder created on the same line or `source`, so use `cd ..` to return to the parent folder or name the branch in the push.

The guard checks the last named branch for a bare push or a push of `HEAD` or `@`. Inside `if` and `case`, the last named branch counts even if the shell skips that switch. It accepts a named return to a feature branch even across semicolons or line breaks when the command starts on a feature branch. If that switch fails, the shell can still run the push. Prefer `&&`. A return with `-` or `@{-1}` needs a single known switch away from the starting feature branch. With upstream push mode, use an explicit feature destination for a new branch whose tracking settings may point to `main` or `master`.

An unreadable switch, including a variable branch name, can block the push. Changing directories with `cd` does not clear a possible protected switch. The guard does not expand variables, resolve the directory stack, follow arbitrary ref edits or carry branch choices across nested shells, including command substitutions such as `$(...)`. The guard does not see a branch switch inside a program or script between the switch and the push. When both the switch and the push use `git -C` to target another repository or worktree, the guard can miss the switch. The guard cannot check the branch in a worktree or clone created earlier in the same shell command. Run those changes separately and check the branch before pushing.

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
