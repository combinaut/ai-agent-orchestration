# Watchers

`orch watch` runs the background jobs for agent and pane activity, GitHub pull requests, usage, answers and releases. The service templates use launchd on macOS and the systemd user manager on Linux.

Run `orch setup` to install the watcher services. Setup detects the Herdr executable and socket. Use `herdr.bin` and `herdr.socket` in [settings](settings.md) to select another installation. Set `watchers.service = false` and rerun setup to opt out. Set `watchers.pr_scope` to a GitHub search qualifier such as `org:example` for the PR watcher, and set `pr.author` for the audit watcher.

```sh
orch doctor --check watchers
orch watch --help
orch watch update --once
```

`--once` runs one pass. `--loop` repeats on an interval (the default for all watchers except `update`, which runs one pass when `--interval` is omitted; installed update services pass `--interval 900`). `--state-dir` selects the watcher's state directory and `--interval` specifies seconds between passes. Run a separate test pass with its own state directory when the service is already enabled. See [GitHub polling](github-polling.md) and [updating](updater.md).

The host watcher reports `HOST READFAIL` and `HOST RECOVERED` when metric collection fails and resumes. If the feed shows `host HEARTBEAT STALE`, check the host watcher. On a confirmed resource alert, stop heavy jobs you own as needed and tell architects whose jobs are affected.
