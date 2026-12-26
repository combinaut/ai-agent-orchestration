# Update orch

Press **prefix+shift+s** in Herdr and open **Update** to check for a release and read its notes. Press **u** to install it. With the update watcher enabled, the update popup can open automatically. Press **r** in that popup to set a reminder, or press **Esc** while it is still checking to close without dismissing the release.

For terminal use:

```sh
orch update check
orch update apply
```

`check` looks for a newer release. `apply` updates the binary and refreshes the kit assets, including skills and hooks. Homebrew installs are upgraded through the tap. For a direct install at `~/.local/bin/orch`, the updater checks the release against its adjacent `.sha256` file, backs up the executable, swaps the binary and verifies `orch --version`. It rotates one backup for verified kit installs. It keeps backups of other programs and unrecognized installs, using a numbered name when `~/.local/bin/orch.previous` is occupied. If verification fails, it restores the previous binary. If the refresh stops after the binary swap, run `orch setup` to finish. Running `orch update apply` again retries a pending refresh for the installed version.

Use `orch update open-popup` to open the update popup from a Herdr terminal. The session-start hook can report an available update when a new session opens.

## Upgrading to the Rust kit

The first time `orch architect status-path` migrates a name-based status file to a workspace-based path, waits in that file appear as new in the To-do panel. Their ages start over, and any dismissed waits still listed in the file appear again.
