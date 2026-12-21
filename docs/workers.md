# Workers and signals

The architect owns dispatch, reviews and handoffs. Each worker runs in its own Herdr pane and worktree. `orch agents` shows owners and roles. `orch worker start` launches a worker in an existing pane, and `orch worker close` closes an owned pane and saves a recovery line.

The incoming architect re-checks any architect-made, predecessor-made, or worker-made decision and notes the result in the handoff.

```sh
orch signal heartbeat --new-job
orch signal ask --question "Which base branch should this use?"
orch signal done --outcome succeeded --report "$report_path" --summary "Implemented and verified the change"
```

The architect can list pending questions with `orch signal list` and answer with `orch signal answer`. For PR work, see [review sweeps](sweep-script.md) and [the acceptance gate](orch-gate.md).
