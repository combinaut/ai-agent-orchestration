# Settings

Global settings are TOML in `~/.orch/settings.toml`. `ORCH_HOME` changes the orchestration directory and `ORCH_CONFIG` selects a specific file. An exported setting overrides its TOML value. See the [global example](../config/orchestration.toml.example) for settings and defaults.

```sh
orch settings
orch settings /path/to/settings.toml
orch settings repo .
orch popup settings
```

`orch settings` prints resolved `ORCH_*` values. `orch settings repo .` prints the repository settings for the current checkout. Commit `.orchestration.toml` for shared repository policy. Use an untracked `.orchestration.local.toml` for personal overrides. In a linked worktree, personal settings from the main checkout are applied before personal settings from the worktree. See the [repository example](../config/repo.orchestration.toml.example).

Use `[providers]` and `[models]` to choose worker runtimes and tiers. Choose a fresh reviewer at a stronger allowed tier when available (Opus for an Opus author). With no stronger allowed tier, use a fresh pane of the strongest allowed tier that did not write the code. Route work involving the agy adapter or watchers, or a HIGH finding, according to the dispatch rules in the [architect skill](../skills/architect/SKILL.md).

## Sidebar

Open `orch popup settings` in Herdr for sidebar and integration controls. See [watchers](watchers.md) for service settings and the [Bash guard](bash-guard.md) for repository guard policy.
