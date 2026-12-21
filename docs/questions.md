# User questions

The questions panel is the Coordinator's only; architects ask the user inline in their own pane with `AskUserQuestion` and keep the question in their status file under `## Waits on the user` until answered. Every Coordinator question pane opens below the caller pane (`HERDR_PANE_ID`) without taking focus. The opener validates `HERDR_PANE_ID` against the live pane list and splits that pane in its workspace. With no caller pane, or one that has disappeared, it falls back to the last `Q: ` pane, then the `To-do` label or `todo` token, then the pane tagged `role=coordinator`.

![The Q panel with the reminder picker open](assets/question-reminders.png)

## Open and close

Create the question's Markdown file under `~/.claude/coordinator/questions/<slug>.md`, then run `orch ask <slug> <file>` or `ask-user-question <slug> <file>`. The pane is labelled `Q: <slug>`. An architect-owned worker question never opens this panel: its architect asks the user inline with `AskUserQuestion` and relays the answer with `orch-signal answer <id> "<text>"`.

The question is rendered by the Rust Markdown viewer `mdcat`, found on `PATH` or at `/opt/homebrew/bin/mdcat`. Successful renders are cached by question text and terminal width. If the viewer is unavailable or fails, the panel shows plain text with one stderr warning and uses plain text for the rest of that panel’s lifetime. The answer controls stay interactive. C0/C1 controls other than newline and tab are stripped from question text and option labels before display.

The Rust binary accepts the same arguments when invoked through an `ask-user-question` symlink. It starts `orch popup questions <file>` in the new pane.

| Command | Effect |
| --- | --- |
| `orch ask <slug> <file>` | Opens the pane. |
| `orch ask close <slug>` | Finds the pane by its exact label, marks the close as intentional, closes it, then removes the question's files. A failed close keeps the files for retry. |
| `orch ask hide <slug>` | Closes the pane and keeps the question files. |

## Keys

| Key | Action |
| --- | --- |
| `1`-`9` | Picks that option id when the file has a `## Options` section, or records the number alone otherwise. |
| `t` | Type an answer; Enter sends it. |
| `d` | Dismiss: writes `answers: DISMISSED <slug>` to the feed, then closes the pane and removes the question. |
| `r` | Remind: opens the same picker as the to-do view's Reminder (`1` 15m, `2` 1h, `3` 2h, `4` 4h, `5` tomorrow 9:00, `t` a typed `30m` or `3h`). Esc cancels it. |

In the Rust popup, use the arrow keys or scroll wheel to read long choices. Esc cancels text entry. Outside text entry, `q` exits the popup and leaves the question files in place. The first successful answer wins. If the Markdown changes while you type, cancel the edit and check the updated choices.

The panel writes `<slug>.answer`. The Rust answers watcher (`orch watch answers`) claims the file, normalises whitespace and publishes `answers: ANSWER <slug>: <text>` to the shared feed Monitor.

## File format

The asker writes `~/.claude/coordinator/questions/<slug>.md`; the panel shows it unchanged:

```markdown
# <the question, one line>

<optional short context, Markdown>

## Options

1. <label>
2. <label>
```

The option id is the digit `1`-`9`, consecutive from `1`; the label is the rest of that one line after `<digit>. `. Duplicate ids are allowed: the last one wins. The renderer escapes option markers and preserves their line breaks so mdcat shows the source ids without renumbering them. An empty label is allowed. The label is whitespace-normalised (leading and trailing whitespace stripped, inner runs collapsed to one space) to match the answers watcher's own collapse.

- With a `## Options` section, key `1`-`9` records `ANSWER <slug>: <id> "<label>"`. A digit with no option records nothing and shows a short status line.
- In that answer line the label is everything between the first double quote after the id and the last double quote of the line, so a parser uses `^([1-9]) "(.*)"$`.
- Key `t` records `ANSWER <slug>: <text>`.
- Without a `## Options` section, key `1`-`9` records the digit alone.

## Remind

A pick writes `answers: REMIND <slug> <YYYY-MM-DD HH:MM>` to the feed and stores the time (epoch seconds) in `<slug>.remind` next to the question. The pane then hides. On its next cycle after that time, the answers watcher reopens the pane and removes the file.

The opener records a live caller in `<slug>.asker-pane`. The watcher tries that pane first when reopening. If the pane has disappeared, the watcher removes the stale file and uses the fallback order above. A reminder without saved metadata clears the watcher’s caller pane and uses the legacy fallback. Close removes this metadata; hide keeps it.

A failed open retries on the next cycle. The Rust watcher saves pending answers before reopening reminders. It allows 10 seconds per open and 20 seconds per pass, oldest reminders first. If the feed cannot be written, nothing changes and the panel stays open.

See [watchers.md](watchers.md) for how the answers watcher claims and publishes answers.
