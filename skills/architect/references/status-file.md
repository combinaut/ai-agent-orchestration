# Status file

Get your shared status file with `orch architect status-path`. It uses your Herdr workspace ID, so you keep using the same path after a rename. Run it before writing status for the first time and before adding or closing a wait on the user.

Run the command before renaming an architect that still uses a name-based file. It moves existing files it recognizes into the shared path. If a file uses a former or custom name, pass its filename without `.md`, for example `orch architect status-path --from old-name`. Pass `--from` for each file that belongs to your workspace. Use the printed path for all later reads and writes.

Rewrite the file on every state change, and keep its `## Closed workers` section: `orch worker close` writes it, and its lines record each closed worker’s resume ID when available.

- `## Open PRs`: only open PRs, each by its full GitHub URL, because Orch Tabs groups it by that URL.
- Under `## Waits on the user`, write one question per bullet. Put progress, grants and reminders elsewhere. Give one sentence of context, 1–4 numbered choices and your pick. Add an optional `[not before: YYYY-MM-DD]` for later and an optional target. A merge needs its PR link and any conditions in the question.

  ```markdown
  - Ask: Which day opens first? | Why: Most trips start later in the week. [1: First free day] [2: Today] [pick: 1] [not before: 2027-01-04] -> Architect::Travel
  - Merge: Merge infra 890? | Why: This fixes the missing-hours report. [1: Yes] [2: Not now] [pick: 1] -> https://github.com/combinaut/infra/pull/890
  ```

- The user can always write back. A device answer counts like a typed answer. Remove answered questions immediately, including replies in chat. After a chat turn, orch holds possible answers for later until you remove the entry or run the supplied `orch todo keep <id>`.
- A merge question closes with its PR. Legacy numbered choices still work. For a follow-up that outlives a PR, target your session.
- A `TODO ANSWER` can arrive for any item. It goes to you, the status-file owner; act on it and remove or update the wait.
- After two days, orch asks about old waits. Remove completed items. For each open wait, run its supplied `orch todo keep <id>`. Unconfirmed waits disappear after 24 live hours. A replacement pauses the clock until delivery and gets at least four live hours.
- The Coordinator derives the immediate user list from these files; never hand-maintain it.
