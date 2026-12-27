# AI usage

Press **prefix+shift+u** in Herdr to open the usage popup. From a terminal, `orch usage` opens the usage view and `orch usage --line` prints the status line summary, with optional `--color` and `--icons`. The usage watcher refreshes saved data for the view. When the cache is at least five minutes old or missing, the status line can also start a background refresh and display the saved data immediately. Setting `herdr.usage_auto_refresh = false` disables automatic refresh.

The popup and status line show only the tools enabled in `providers.enabled`. Disabled tools keep their saved readings and skip quota checks. Press **r** in the popup to refresh after changing tools.

The usage service reads up to 256 of the newest fresh Claude samples per pass. Each sample has a 32 KiB limit. Failed probes retain saved readings. The answers watcher checks quota in Herdr every two minutes and opens a warning for an eligible window. Set `herdr.quota_popup = false` to disable these warnings.
