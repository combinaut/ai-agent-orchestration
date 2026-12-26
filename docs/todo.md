# To-do pane and popup

The to-do list collects questions from the **Waits on the user** section of each architect’s status file and open questions in chat panes. A chat question and a status item can appear as two rows for the same matter. Try `orch todo --demo` to practice with sample items. Demo answers stay local.

## Keep a pane beside the Coordinator

Run `orch pane todo` from the Coordinator’s Herdr pane. It opens or reuses a **To-do** pane running `orch todo --follow`. Set `herdr.todo_pane = false` in your settings and run `orch pane todo` to close it.

Type an item number and press **a** to answer. Press **Enter** after the number or click the row to jump to the owning pane. A successful jump removes a status item from the list. For a chat question, press **Enter** to focus the pane and answer there. The question stays listed while the box is open. Use **Page Up** and **Page Down** to browse.

## Open the popup

Press **prefix+t** in Herdr. The command equivalent is `orch todo --open-popup`. In an interactive terminal, run `orch todo`. Use the arrow keys or type a number to select a row.

| Key | Action |
| --- | --- |
| Enter | Focus the owning pane and keep the item listed. |
| a | Answer a status item. A numbered choice queues immediately. Press **t** to type a custom reply, then **Enter** to queue it. |
| c | Cancel a queued answer before delivery. |
| r | Set a reminder, or cancel one on a deferred item. |
| s | Show or hide deferred items. |
| d | Dismiss the item until its text changes. |
| Esc | Cancel editing or close the list. |

Outside an interactive terminal, `orch todo` merges status files and open chat questions into the published list. Use `orch todo --popup` to request the interactive view explicitly.
