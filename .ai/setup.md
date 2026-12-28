---
applyTo: "get.sh, src/cli/setup*.rs, src/cli/setup/**, src/cli/update.rs, src/domain/setup/**, src/domain/update/**, src/external/setup/**, src/external/update/**, src/tui/setup/**, src/tui/update/**, tests/setup*.rs, tests/update.rs"
paths:
  - "get.sh"
  - "src/cli/setup*.rs"
  - "src/cli/setup/**"
  - "src/cli/update.rs"
  - "src/domain/setup/**"
  - "src/domain/update/**"
  - "src/external/setup/**"
  - "src/external/update/**"
  - "src/tui/setup/**"
  - "src/tui/update/**"
  - "tests/setup*.rs"
  - "tests/update.rs"
trigger: model_decision
description: "Read this orch guide on setup and updates before working on get.sh, src/cli/setup*.rs, src/cli/setup/**, src/cli/update.rs, src/domain/setup/**, src/domain/update/**, src/external/setup/**, src/external/update/**, src/tui/setup/**, src/tui/update/**, tests/setup*.rs, tests/update.rs."
---

# Setup and updates

- Plan changes from facts before writing. Keep the terminal wizard and plain output on the same plan. A second run must preserve user edits outside managed sections.
- Check ownership and destination type before replacement. Refuse ambiguous conflicts. Back up displaced files, preserve permissions and stage writes beside the destination for atomic rename.
- Track undo operations for each applied change. On failure, restore saved state and report any incomplete recovery with the backup location. Never discard the only copy of user data.
- Detect the installation from the executable path. Let Homebrew manage its own binary. Direct installs from `get.sh` use `~/.local/bin/orch`. Refuse unknown locations.
- For direct downloads, select the matching OS and CPU and verify the SHA-256 digest before replacing the executable. Exercise mismatch and interrupted update paths in a temporary home.
