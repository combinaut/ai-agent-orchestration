# Install and set up orch

The release provides native binaries for macOS and Linux on ARM64 and x86_64. The Linux binaries use GNU libc and system SQLite. Setup needs Git, `curl` and `jq`. GitHub features also need an authenticated GitHub CLI. For Herdr integration, use Herdr 0.9 or newer. The Herdr sidebar needs 0.9.5 or newer.

```sh
brew install combinaut/tap/orch
orch setup
```

For a direct install, use [`get.sh`](../get.sh).

```sh
curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh -o /tmp/orch-get.sh
bash /tmp/orch-get.sh
```

The script checks the release binary against its adjacent SHA-256 file before moving it to `~/.local/bin/orch`. Add `~/.local/bin` to your shell's `PATH` for later sessions. The script starts setup after the binary is in place.

| Command | Use |
| --- | --- |
| `orch setup` | Configure the kit, install shared skills and hooks, and apply the selected integrations. |
| `orch setup plan --source .` | Preview using the current checkout as the source for first-install files. |
| `orch setup --print-repo-path` | Show where the kit checkout will live. |
| `orch setup --links-only` | Synchronize links and shared rules. |
| `orch setup undo` | Restore the recorded installation with current orchestration data. |
| `orch doctor --json` | Print installation checks as JSON. |

See [settings](settings.md) for the configuration file and [the updater](updater.md) for later releases.
