# Settings

Global settings are TOML in `~/.orch/settings.toml`. `ORCH_HOME` changes the orchestration directory and `ORCH_CONFIG` selects a specific file. An exported setting overrides its TOML value. See the [global example](../config/orchestration.toml.example) for settings and defaults.

Press **prefix+shift+s** in Herdr to open settings. From a terminal, use the following commands.

```sh
orch settings
orch settings /path/to/settings.toml
orch settings repo .
orch popup settings
```

`orch settings` prints resolved `ORCH_*` values. `orch settings repo .` prints the repository settings for the current checkout. Commit `.orchestration.toml` for shared repository policy. Use an untracked `.orchestration.local.toml` for personal overrides. In a linked worktree, personal settings from the main checkout are applied before personal settings from the worktree. See the [repository example](../config/repo.orchestration.toml.example).

Open the **Models** tab to choose worker families and tiers. Press **Enter** on a model or effort row to open its list, then use the arrow keys and **Enter** to pick a value or **Esc** to cancel. Choose **Other…** to enter a custom model ID. Press **a** to save the change. The corresponding TOML sections are `[providers]` and `[models]`. See [model selection](models.md) for dispatch, usage balancing and review rules.

In **Models**, **Panels**, **Source control** and **Advanced**, press **Enter** to edit a setting, **u** to stage its default or **/** to filter. Press **a** from any tab to apply pending changes across all tabs. In **Advanced**, press **o** to open the settings file in your editor.

Follow the [independent review policy](models.md#independent-review) for reviewer tiers. For changes to the agy adapter or watchers, follow the [architect’s escalation rules](../skills/architect/SKILL.md).

## Herdr

The **Panels** tab controls to-do, usage, quota and update popups. In **Appearance**, press **Tab** to switch between the **Sidebar** and **Status line** sections. Sidebar display options are below the architect list. In Status line, press **Space** to toggle a block or **Shift+↑/↓** to move it. Press **r** to revert pending edits in the focused section.

See [watchers](watchers.md) for service settings and the [Bash guard](bash-guard.md) for repository guard policy.
