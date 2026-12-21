# Bash guard

`orch guard` reads the hook's JSON event from standard input and checks the shell command in its working directory. Setup registers the hook for supported agent tools. The guard enforces protected branch and process rules, and checks commands that download and run scripts. The Claude hook can ask for approval. The Codex hook uses `orch guard --codex` and denies requests that need confirmation. The agy adapter uses `orch guard --agy`.

Set `guard.big_repo` in `.orchestration.toml` when broad Git object reads are costly.

```toml
[guard]
big_repo = true
```

Use directory-scoped `rg` for searches. Use `git show <ref>:<path>` to read a file on another ref. See [settings](settings.md) for repository and personal configuration.
