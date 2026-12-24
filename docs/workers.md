# Workers and signals

The architect [chooses a model](models.md) for each task, dispatches workers and manages reviews and handoffs. Each worker runs in its own Herdr pane and worktree. `orch agents` shows owners and roles. `orch worker start` launches a worker in an existing pane, and `orch worker close` closes an owned pane and saves a recovery line.

The incoming architect re-checks any architect-made, predecessor-made, or worker-made decision and notes the result in the handoff.

A worker can ask its architect a question. For example:

```text
Which base branch should this use?
```

Set `question` to the message and `report_path` to the worker’s report path.

```sh
orch signal heartbeat --new-job
orch signal ask --question "$question"
orch signal done --outcome succeeded --report "$report_path" --summary "Implemented and verified the change"
```

The architect can list pending questions with `orch signal list` and answer with `orch signal answer`. For PR work, see [review sweeps](sweep-script.md) and [the acceptance gate](orch-gate.md).

Reserve `coordinator` for the Coordinator. Worker completion records have a 1 MiB limit including history. The kit drops the oldest completions to fit the new record and rejects a completion that cannot fit on its own.
