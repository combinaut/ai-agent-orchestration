# Watchers

`orch watch` runs the background jobs for agent and pane activity, GitHub pull requests, usage, answers and releases. The service templates use launchd on macOS and the systemd user manager on Linux.

Run `orch setup` to install the watcher services. Setup detects the Herdr executable and socket. Use `herdr.bin` and `herdr.socket` in [settings](settings.md) to select another installation. Set `watchers.service = false` and rerun setup to opt out. Set `watchers.pr_scope` to a GitHub search qualifier such as `org:example` for the PR watcher, and set `pr.author` for the audit and authored PR watchers.

```sh
orch doctor --check watchers
orch watch --help
orch watch update --once
```

`--once` runs one pass. `--loop` repeats on an interval by default. `cycle` and `check` always run one batch. `update` runs one pass when `--interval` is omitted unless you pass `--loop`. Installed update services pass `--interval 900`.

`--state-dir` selects the watcher's state directory and `--interval` specifies seconds between passes. With an explicit state directory, the usage watcher holds `usage.lock` until it exits. Run a separate test pass with its own state directory when the service is already enabled. See [GitHub polling](github-polling.md) and [updating](updater.md).

The host watcher reports `HOST READFAIL` and `HOST RECOVERED` when metric collection fails and resumes. If the feed shows `host HEARTBEAT STALE`, check the host watcher. On a confirmed resource alert, stop heavy jobs you own as needed and tell architects whose jobs are affected.

The inbox reports three consecutive usage scan failures and announces recovery. A recovered heartbeat cancels pending stale alerts. The update watcher has 1,020 seconds between completed passes before a stale alert. The hog watcher records executable names for the process and its parents.

If the feed reports `STATE RESET`, the watcher has started a fresh database. The alert gives the location of the archived database. Check the path in any cursor error and restore a JSON object from a valid backup.

The PR watcher reports unresolved threads even when a pull request has no checks. If owner lookup fails, the authored PR watcher keeps the last known owners and reports `PULLS READFAIL owners`.
