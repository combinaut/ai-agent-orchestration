---
applyTo: "src/cli/guard.rs, src/cli/guard/**, src/domain/guard/**, src/external/guard/**, tests/guard*.rs, tests/guard/**, docs/bash-guard.md"
paths:
  - "src/cli/guard.rs"
  - "src/cli/guard/**"
  - "src/domain/guard/**"
  - "src/external/guard/**"
  - "tests/guard*.rs"
  - "tests/guard/**"
  - "docs/bash-guard.md"
trigger: model_decision
description: "Read this orch guide on shell guard before working on src/cli/guard.rs, src/cli/guard/**, src/domain/guard/**, src/external/guard/**, tests/guard*.rs, tests/guard/**, docs/bash-guard.md."
---

# Shell guard

- A denial wins over every approval request and allow decision. Check the whole command, including wrappers, substitutions and referenced scripts. Keep the scan budget bounded. Fail closed on unreadable command payloads or exhausted budgets.
- Read Bash input from `tool_input.command` and top-level `cwd`. Silent exit 0 allows. Exit 2 denies with a reason on stderr. Strict input errors exit 1 and the agy adapter denies them.
- For download-and-run without a denial, Claude receives a PreToolUse `ask`. Codex and agy deny with instructions to ask the user first.
- Decode agy arguments once for `run_command` and `manage_task` with `send_input`. Deny malformed replies and timeouts. Keep stdout reserved for the hook response.
- Check policy changes against the [guard cases](../tests/guard/README.md). Treat fixture commands as data.
