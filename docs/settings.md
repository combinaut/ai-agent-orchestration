# Settings

Global settings are TOML in `~/.orch/settings.toml`. `ORCH_HOME` changes the orchestration directory and `ORCH_CONFIG` selects a specific file. An exported setting overrides its TOML value. See the [global example](../config/orchestration.toml.example) for settings and defaults.

Press **prefix+shift+s** in Herdr to open settings. Herdr draws the popup frame and title. From a terminal, use the following commands.

```sh
orch settings
orch settings /path/to/settings.toml
orch settings repo .
orch popup settings Models
orch settings --open-popup "Status line"
```

`orch settings` prints resolved `ORCH_*` values. `orch settings repo .` prints the repository settings for the current checkout. Commit `.orchestration.toml` for shared repository policy. Use an untracked `.orchestration.local.toml` for personal overrides. In a linked worktree, personal settings from the main checkout are applied before personal settings from the worktree. See the [repository example](../config/repo.orchestration.toml.example).

Under `[review]`, set `attribution_trailer = false` in the global settings (or `ORCH_REVIEW_ATTRIBUTION_TRAILER=0`, default on) to leave out the attribution trailer and `Sent by` lines from sweep comments, review bodies, inline review comments, and dispatched review prompts; repository files cannot set it.

Use **↑/↓** to select a page. Press **→** or **Enter** to focus the page and **←** to return to the list. **Tab** switches focus between the two. On narrow terminals, the popup opens with the list and shows one side at a time.

In **Models**, **Panels**, **Source control** and **Advanced**, press **Enter** to edit a setting, **u** to stage its default or **/** to filter. In model and effort lists, press **Enter** to pick a value or **Esc** to cancel. Choose **Other…** to enter a custom model ID. In **Advanced**, **o** opens the settings file in your editor.

In **Doctor**, press **Enter** to preview the selected fix or **f** to preview all available fixes. Review the list before pressing **Enter** to run it. Fix all can upgrade older models you chose on purpose. Press **Esc** to cancel, **l** to view the log, **r** to rerun checks or **i** for AI advice when `doctor.ai` is enabled. Doctor checks settings, watcher heartbeats (passing when `watchers.service = false`), published releases and clone state, Herdr and its Claude and Codex hooks, obsolete guard script references (**Guard hooks**), Gemini and Codex rules, worktrees, heavy slots, bindings, and tool versions. From a terminal, run `orch doctor` (with optional `--json`, `--ai`, `--advisor`, or `--check watchers`).

Doctor checks Herdr key bindings and plugin links, and skips the sidebar icon font, the setup links manifest and legacy path links.

Press **a** to apply changes across all pages. A dot marks each page with changes waiting to be applied. **Esc** cancels the active editor or picker. When the list or a page has focus, **Esc** closes settings and asks what to do with any pending changes.

The **Models** page edits the `[providers]` and `[models]` sections. See [model selection](models.md) for dispatch, usage balancing and review rules.

Follow the [independent review policy](models.md#independent-review) for reviewer tiers. For changes to the agy adapter or watchers, follow the [architect’s escalation rules](../skills/architect/SKILL.md).

## Herdr

Open **Panels** to configure to-do, usage, quota and update popups. Under **Sidebar**, open **Order & colours** to arrange architects and choose from 16 group colours with **c**. **Rows**, **Marks & timing**, and **Theme & tab bar** control the sidebar display. In **Status line**, press **Space** to toggle a block or **Shift+↑/↓** to move it. Press **r** to revert pending edits on the selected setting or in the sidebar editor.

In **Order & colours**, press **Enter** on **Architect name** or **Name separator**. The list previews your edit. Press **Enter** to save or **Esc** to cancel. Running architects keep their names until restart.

In `[architects]`, set `name_format` to a string containing `{name}` once. The default is `Architect::{name}`. Set `name_separator` to the text between parts, by default `::`. Include at least one character outside ASCII letters and digits. For example, `name_format = ">>{name}"` and `name_separator = "/"` show `Agent::Tooling` as `>>Agent/Tooling`.

See [watchers](watchers.md) for service settings and the [Bash guard](bash-guard.md) for repository guard policy.

## Phone app

In `[remote]`, `stay_signed_in` sets how long a phone stays signed in to `orch remote` without use. Choose `"5 minutes"`, `"1 hour"`, `"12 hours"`, `"7 days"` or `"30 days"` (the default). Any other value is an error. A shorter time counts at once for phones that are signed in, a longer one from their next use on. A restart of `orch remote` keeps phones signed in. Sign out, `orch remote lock-out NAME` and `orch remote off` end their sessions. Builds without `orch remote` check the setting and do not use it.
