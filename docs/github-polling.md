# GitHub polling

Use `orch github poll` for repeated GitHub CLI reads from worker and watcher loops. It shares admission and cooldown state across processes. Reuse watcher events where they already supply the result. If a read fails, keep the last successful result and surface repeated failures.

Use `orch github write` for GitHub CLI writes. It serializes writes and retries explicit secondary rate limits. On a transport failure, check GitHub for the result before retrying the write.
