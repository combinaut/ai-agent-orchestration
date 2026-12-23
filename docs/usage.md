# AI usage

Press **prefix+shift+u** in Herdr to open the usage popup. From a terminal, `orch usage` opens the usage view and `orch usage --line` prints the status line summary, with optional `--color` and `--icons`. The usage watcher refreshes saved data for the view. When the cache is at least five minutes old or missing, the status line can also start a background refresh and display the saved data immediately. Setting `herdr.usage_auto_refresh = false` disables automatic refresh.
