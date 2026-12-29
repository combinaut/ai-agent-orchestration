# Review sweeps

`orch sweep run` reviews a PR at a specific head against the selected base ref. It splits changed files into slices, starts reviewers, validates their findings and writes a record. Use `orch sweep plan` to inspect the slices without starting reviewers.

```sh
orch sweep run --pr "$pr_url" --head "$head_sha" --base-ref origin/main
orch sweep check --record "$record_path" --head "$head_sha" --session "$session_id" --exact
```

Each run prints `RECORD_ID`, the SHA-256 of the full record as compact JSON with sorted keys. The cache stores each result under `~/.cache/review-prs/sweeps/<owner>/<repo>/<number>/<id>.json`. Two runs at one head keep both results. Use `--record` for a separate export outside the cache.

## The gate

`orch sweep record gate` checks the newest trusted `orch sweep run` comment for the exact head (not a local `/finalize-sweep` record). Use `--review-id <id>` to check a specific approval. `orch sweep check` verifies a local record and its transcript evidence. Pass `--exact` when the record must match the specified head. Pass `--sweep-record <id>` to `orch sweep post-review` with the ID of the published record you read. The review gets a visible `Sweep record: <id>` line. The gate checks that record against the live head and merge base. A missing or edited record blocks approval. Reviews without a citation use the latest eligible comment. See [PR acceptance](orch-gate.md).
