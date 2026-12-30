---
applyTo: ".github/**, mise.rust.toml, .cargo/**, get.sh, release-please-config.json, .release-please-manifest.json, docs/ci.md"
paths:
  - ".github/**"
  - "mise.rust.toml"
  - ".cargo/**"
  - "get.sh"
  - "release-please-config.json"
  - ".release-please-manifest.json"
  - "docs/ci.md"
trigger: model_decision
description: "Read this orch guide on ci and releases before working on .github/**, mise.rust.toml, .cargo/**, get.sh, release-please-config.json, .release-please-manifest.json, docs/ci.md."
---

# CI and releases

- Keep local mise checks aligned with CI on Ubuntu and macOS. Both run formatting, file and nesting checks, Clippy with warnings denied, dependency checks and the full Rust suite.
- Keep the PR Tabs path filter aligned with extension and native host inputs. Check lint, types, tests and the committed extension build together.
- Check shell scripts with ShellCheck and shfmt, Markdown with rumdl and offline links with Lychee. Render the Homebrew formula with fixture assets and verify its fields. Require `brew style` on macOS CI.
- Release Please manages versions, the lockfile, changelog and draft release. Stage native binaries for Apple silicon Macs and Linux on ARM64 and x86_64. Each binary must match the tag version. The release binary must fit within 16 MiB until installed copies of orch through v1.6.2 accept 200 MiB.
- Pair each `orch-<target>` with `orch-<target>.sha256` containing the lowercase digest, two spaces and the filename. Publish only after all three pairs pass. Leave failures in draft.
- The tap job opens a formula PR in `combinaut/homebrew-tap` using the published assets and checksums. A missing `HOMEBREW_TAP_TOKEN` skips that job's update. See [CI and releases](../docs/ci.md).
