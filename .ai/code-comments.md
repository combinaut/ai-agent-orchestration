---
applyTo: "**/*.rs, **/*.ts, **/*.sh, .github/**/*.yml, **/*.toml"
paths:
  - "**/*.rs"
  - "**/*.ts"
  - "**/*.sh"
  - ".github/**/*.yml"
  - "**/*.toml"
trigger: model_decision
description: "Read this orch guide on code comments before working on **/*.rs, **/*.ts, **/*.sh, .github/**/*.yml, **/*.toml."
---

# Code comments

- Prefer a precise name or type. Add a comment only for a constraint the code cannot express.
- State a current fact in one line, two at most. Apply the same rule to rustdoc, test names and descriptions.
- Keep history, comparisons, bug narratives and extended rationale in the commit or PR description.

For example, a protocol constraint belongs beside the frame reader.

```rust
// Chrome prefixes each frame with a native-endian u32 byte count.
```
