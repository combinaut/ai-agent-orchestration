# Status file

Get your shared status file with `orch architect status-path`. It uses your Herdr workspace ID, so you keep using the same path after a rename. Run it before writing status for the first time and before adding or closing a wait on the user.

Run the command before renaming an architect that still uses a name-based file. It moves existing files it recognizes into the shared path. If a file uses a former or custom name, pass its filename without `.md`, for example `orch architect status-path --from old-name`. Pass `--from` for each file that belongs to your workspace. Use the printed path for all later reads and writes.

Rewrite the file on every state change, and keep its `## Closed workers` section: `orch worker close` writes it, and its lines record each closed worker’s resume ID when available.

- `## Open PRs`: only open PRs, each by its full GitHub URL, because Orch Tabs groups it by that URL.
- `## Waits on the user`: kept current, one `- <what> -> <session name or GitHub URL>` per item. A target that is one GitHub PR or issue URL closes the item once that PR merges or closes, whatever the text says, unless the item has `[<n>:` answer choices; a wait that must outlive the PR (a follow-up after a merge, a question about it) targets a session name instead, and one item covers one PR or issue.
- The user can answer every item with free text (`a`, then type). A question item gives choices, `- <what> [1: <choice>] [2: <choice>] -> <target>` (consecutive 1–9, labels at most 512 characters), so the user answers with one key; never ask them to "say <word>".
- A `TODO ANSWER` can arrive for any item. It goes to you, the status-file owner; act on it and remove or update the wait.
- After two days, orch asks about old waits. Remove completed items. For each open wait, run its supplied `orch todo keep <id>`. Unconfirmed waits disappear after 24 live hours. A replacement pauses the clock until delivery and gets at least four live hours.
- The Coordinator derives the immediate user list from these files; never hand-maintain it.
