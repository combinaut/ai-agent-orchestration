# PR acceptance gate

`review.acceptance_gate` in `.orchestration.toml` on the live base defaults to `true`. When it is enabled, `orch github write pr ready` and `orch github write pr merge` require `orch gate check <pr-url>` to pass for the current head. When `review.acceptance_gate = false`, the wrapper skips the gate and the local `review.finalize_commands` (`/finalize-sweep` and `orch-sweep-record check`) flow applies.

## Who runs what (gate enabled)

- **Author** (in its Herdr session): runs `orch gate record-author <pr-url> --head <sha>` for the current head, opens the draft PR, waits for CI, and at the final head runs `/pr-defend` and records it with `orch gate record-defend <pr-url> --head <sha>`. Do not run `/finalize-sweep`; the gate reads only the published comment of a full `orch sweep run` at the exact head.
- **Checker** (a different Herdr session): runs `orch sweep run --pr <pr-url> --head <sha> --base-ref origin/<base>` (which publishes the sweep comment) unless an acceptable full `orch-sweep` comment already exists for that head and live merge base, then posts the verdict with `orch sweep post-review --pr <pr-url> --head <sha> --event APPROVE --sweep-record <id> --input -` (review JSON on stdin). On an own PR, GitHub refuses `APPROVE` and `orch sweep post-review` posts a `COMMENT` starting with `Verdict: APPROVE`, which the gate accepts. Do not restrict the checker brief with "no GitHub writes".
- **Architect**: runs `orch gate check <pr-url>` at the final head, then `orch github write pr ready <pr-url>` and `orch github write pr merge <pr-url>`.

1. **Independent review.** Author records `orch gate record-author`; a separate reviewer posts approval via `orch sweep post-review`.
2. **Finalize sweep.** Checker runs `orch sweep run` for the exact head and live merge base, and the review addresses or disputes each open fix finding. An empty `review.finalize_commands` list disables this check.
3. **PR defense.** Author runs `/pr-defend` for the head and records it with `orch gate record-defend`.

Any new commit invalidates the head records; repeat all steps at the new head. See [repository settings](settings.md) and [review sweeps](sweep-script.md).
