---
applyTo: "src/**/*.rs, tests/**/*.rs, Cargo.toml, Cargo.lock, clippy.toml, deny.toml, .cargo/**"
paths:
  - "src/**/*.rs"
  - "tests/**/*.rs"
  - "Cargo.toml"
  - "Cargo.lock"
  - "clippy.toml"
  - "deny.toml"
  - ".cargo/**"
trigger: model_decision
description: "Read this orch guide on rust before working on src/**/*.rs, tests/**/*.rs, Cargo.toml, Cargo.lock, clippy.toml, deny.toml, .cargo/**."
---

# Rust

- Use Rust 2024 throughout the kit. Expose a command or tab only when its implementation is in Rust. No Python bridges, wrappers or glue.
- Check for a maintained crate before writing a parser, terminal driver, lock or retry loop. Name the crate considered in the brief or review. Pin direct dependencies with exact `=x.y.z` requirements, update the lockfile and check advisories and licenses.
- Name modules after their job. Keep items private or `pub(crate)` where possible. Document public items with rustdoc. Unsafe code is forbidden.
- Use types for identifiers, enums for alternatives and named exit codes. Return typed errors and add context at the command boundary. Reserve `unwrap` and `expect` for tests.
- Keep Rust files within 200 lines. Clippy thresholds are 34 lines per function and cognitive complexity 10. Keep body nesting to two levels. Extract inner loops into named helpers.
- Use early returns and exhaustive matches to avoid long conditional chains. Split by responsibility. Never suppress flat-code checks.
- For concurrent work, name limits for in-flight calls, queue depth, memory, retries and timeouts. Exercise overload and recovery at the limit.
