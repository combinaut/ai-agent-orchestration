# Architecture

`orch` contains the CLI, settings, hooks, watchers, the terminal UI and release handling. Setup maintains a kit checkout for shared skills, service templates and integration assets.

The Coordinator maintains the overall work queue. Architects own projects and supervise workers in dedicated panes and worktrees. Send a question, an order or an event that needs action. Routine information goes to `coordinator-fyi.log`. Use a fresh pane for a review. The dispatch rules cover work involving the agy adapter or watchers, or a HIGH finding.

Before resuming an initiative, read the handoff, standing decisions (including any linked rules index), the files listed under “Rules that bit us,” and `~/.claude/coordinator/notes.md`. When active decisions or rule links would push the handoff past ~12,000 characters, move the overflow into `decisions_<initiative>.md` (or a rules index) behind one compact link. Use `orch composer-state` to check for unfinished input before recycling a Claude pane.

- [Workers and signals](workers.md), [questions](questions.md) and [heavy-job slots](heavy-slot.md)
- [PR reviews](pr-reviews.md), [review sweeps](sweep-script.md) and [the acceptance gate](orch-gate.md)
- [GitHub polling](github-polling.md), [PR tabs](pr-tabs.md) and [watchers](watchers.md)
- [Usage](usage.md) and [the Claude status line](status-line.md)
