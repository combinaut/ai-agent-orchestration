# GitHub polling

Use `orch github poll` for repeated GitHub CLI reads from worker and watcher loops. It accepts read commands such as `pr view` and `run list`, API GET requests and GraphQL queries supplied inline or with `-F query=@file`. It shares admission and cooldown state across processes. Reuse watcher events where they already supply the result. If a read fails, keep the last successful result and surface repeated failures.

Use `orch github write` for GitHub CLI writes. It serializes writes and retries explicit secondary rate limits. On a transport failure, check GitHub for the result before retrying the write.

The poller holds the read lock for the request. A self-approval fallback reports `REVIEW COMMENT` and includes the approval verdict in the review body. If dispatch finds an existing review worktree or leaves a dirty worktree open, inspect its contents and use `git worktree remove` on the reported path once it is clean.
