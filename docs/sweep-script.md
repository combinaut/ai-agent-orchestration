# Review sweeps

`orch sweep run` reviews a PR at a specific head against the selected base ref. It splits changed files into slices, starts reviewers, validates their findings and writes a record. Use `orch sweep plan` to inspect the slices without starting reviewers.

```sh
orch sweep run --pr "$pr_url" --head "$head_sha" --base-ref origin/main
orch sweep check --record "$record_path" --head "$head_sha" --session "$session_id" --exact
```

## The gate

`orch sweep record gate` checks for a published record trusted by the repository's gate. `orch sweep check` verifies a local record and its transcript evidence. Pass `--exact` when the record must match the specified head. See [PR acceptance](orch-gate.md).
