# Update orch

```sh
orch update check
orch update apply
```

`check` looks for a newer release. `apply` updates the binary and refreshes the kit assets, including skills and hooks. Homebrew installs are upgraded through the tap. A direct install at `~/.local/bin/orch` downloads the release binary and its adjacent `.sha256` file, checks the digest, and then replaces the binary.

Use `orch update open-popup` to open the Herdr update view. With the update watcher enabled, the kit checks periodically. The session-start hook can report an available update when a new session opens.
