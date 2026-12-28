# User questions

After setup, the Coordinator writes the question to `~/.orch/state/questions/<slug>.md` or `$ORCH_USER_QUESTIONS_DIR/<slug>.md` when that variable is set. It then runs `orch ask <slug> <file>` to open it in a Herdr pane. Use `orch ask hide <slug>` to keep the files and close the pane. Use `orch ask close <slug>` to close the pane and remove the files. If an answer is unread, close leaves the question open. Retry after the answers watcher picks it up.

An optional `## Options` section can list choices numbered 1 to 9. Press a matching digit or press `t` to type an answer. Press `d` to dismiss or `r` to set a reminder. After an answer in a popup session, `d`, `r`, and further answer keys do nothing (first answer wins within the session). Press Escape to leave the open question or to cancel an edit.

The panel writes a sibling `.answer` file. The answers watcher publishes the result and reopens panes with due reminders. Workers ask their owning architect through `orch signal ask`. See [workers](workers.md).
