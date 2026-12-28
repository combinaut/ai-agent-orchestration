# PR acceptance gate

Run `orch gate check <pr-url>` for the current head. With `review.acceptance_gate` enabled on the live base, `orch github write pr ready` and `orch github write pr merge` require all three checks to pass.

1. **Independent review.** Each author runs `orch gate record-author <pr-url> --head <sha>` from their Herdr session. A separate reviewer submits approval with `orch sweep post-review --pr <pr-url> --head <sha> --event APPROVE --input -`, supplying review JSON on standard input.
2. **Finalize sweep.** Run `orch sweep run --pr <pr-url> --head <sha> --base-ref origin/main` with the PR's base ref. Publish the record and address or dispute each finding. An empty `review.finalize_commands` list disables this check.
3. **PR defense.** Run `/pr-defend` for the head and record it with `orch gate record-defend <pr-url> --head <sha>`.

Repeat the checks when the head changes. See [repository settings](settings.md) and [review sweeps](sweep-script.md).
