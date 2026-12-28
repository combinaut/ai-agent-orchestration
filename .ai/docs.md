---
applyTo: "README.md, docs/**, skills/**, .ai/**, AGENTS.md, CLAUDE.md, GEMINI.md"
paths:
  - "README.md"
  - "docs/**"
  - "skills/**"
  - ".ai/**"
  - "AGENTS.md"
  - "CLAUDE.md"
  - "GEMINI.md"
trigger: model_decision
description: "Read this orch guide on documentation before working on README.md, docs/**, skills/**, .ai/**, AGENTS.md, CLAUDE.md, GEMINI.md."
---

# Documentation

- Lead with the user's task. Give the shortest working steps, expected result and any action needed on failure. Use plain language and present tense.
- Run each example against the checkout. Verify flags, defaults, paths and output. Exercise setup and service examples only in isolated fixtures with fake services.
- Keep shared instructions in one guide and link to it. Check relative links from the file containing them. Keep guide paths in sync with the root index.
