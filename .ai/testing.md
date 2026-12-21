---
applyTo: "tests/**, src/**/*.rs, chrome/pr-tabs/test/**"
paths:
  - "tests/**"
  - "src/**/*.rs"
  - "chrome/pr-tabs/test/**"
trigger: model_decision
description: "Read this orch guide on testing before working on tests/**, src/**/*.rs, chrome/pr-tabs/test/**."
---

# Testing

- Write one Rust test per behaviour. Extend an existing case or use table rows for input variants. Test decisions in memory with explicit time. Use a readiness signal or bounded wait for processes. Never synchronize with sleeps. Investigate flakes as bugs.
- Give each integration case a fresh temporary home. Clear inherited config, credentials and socket paths. Put fake `gh`, `herdr` and service managers first on the child PATH. Never contact live Herdr, launchd or systemd or write to the user's home.
- Exercise the binary for observable contracts such as stdin, exit status, stdout and stderr. Use saved terminal frames for layout. Setup fixtures read the committed Git tree.
- Keep fixes focused on demonstrated behaviour. Skip speculative infrastructure simulations and assertions that repeat configuration values. Get explicit user approval for any check of a silent cross-client configuration invariant.
- Before full suites, check file handles, memory and active jobs. Use the heavy-slot invocation in [Kit guidelines](guidelines.md). Monitor resource use and close only processes you started.
