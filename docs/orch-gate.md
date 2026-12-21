# PR acceptance gate

Run `orch gate check <pr-url>` in the PR checkout. The gate checks review and sweep evidence for the current head, using repository policy from the live base. Set `review.acceptance_gate` and `review.finalize_commands` in repository [settings](settings.md). See [review sweeps](sweep-script.md) for record checks.
