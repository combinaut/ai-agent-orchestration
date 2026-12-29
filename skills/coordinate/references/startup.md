# Required command walkthroughs

Read this file before the action named by its SKILL.md link. All source command requirements and caveats below remain in force.

1. For each architect, read the file printed by `orch architect status-path <workspace-id>` for open PRs, waits-on, and next step. Run that command before renaming an architect with a legacy status file.
2. `ListAgents`. When you need Herdr pane, status, workspace or owner data, run `orch-agents` (one line per agent), never the raw `herdr agent list` JSON (about 10k tokens); it is not a startup read. Every interactive session tagged `role=architect` is yours; so are any named helper sessions the user points out, for reading only. Announce your Coordinator session name once through the native channel as an FYI ending with "no reply needed"; do not request a status acknowledgement from every architect. When the user gives an architect an instruction that touches others, the architect tells you.
3. Ask only architects whose status file is missing, older than their last state change, or older than 2 hours. Build the initial overview from status files and necessary replies.
4. Tag your own pane: `herdr pane report-metadata "$HERDR_PANE_ID" --source orchestrate --token role=coordinator`.
5. Run `orch doctor --check watchers`. If it reports missing or stale producers, tell the user which watcher events may be missing and that `orch setup` installs the services by default. Stop every Monitor you inherited. Arm one Monitor on `orch watch feed`. The Monitor expires after 30 minutes. On the expiry notification, immediately arm one replacement on the same command.
6. Run `orch bind-self --output ~/.claude/coordinator/watchers/bindings/coordinator.json`. Run it as one Bash call on its own (never chained with `&&`, `;` or a pipe; auto mode denies a chained call). `orch setup` installs the allow rule for exactly this command, so run it yourself and do not ask the user. If auto mode still blocks it, tell the user once.
7. Run `orch pane todo`. It opens the to-do pane (label `To-do`) beside your pane without focus, or moves one from another tab beside your pane without focus; a same-tab pane stays put. With the pane on, exit 1 means an existing pane's caller or tab cannot be determined; exit 69 means `HERDR_PANE_ID` is not set when no To-do pane exists; tell the user. With `herdr.todo_pane = false` the command opens nothing, closes every `To-do` pane and exits 0; exit 1 then means a close failed, tell the user. Run it with the pane off too.

## Start a new architect

Run `orch architect start "Agent::Tooling"` from the desired directory, or pass `--cwd <dir>`. By default the command creates a workspace. Pass `--workspace <id>` to create a tab in a workspace without a live architect. The command names the workspace `Agent::Tooling`, the Claude session and tab using the shown name from `orch architect names "Agent::Tooling"`, and the Herdr agent `agent-tooling`. It tags the pane `role=architect` and the workspace `owner=<Coordinator workspace id>`.

The command prints the new pane and session name. If the area is already running, it reports the existing pane. For a fresh start, the first prompt includes the literal binding path. Require the architect's bind confirmation and a native round-trip before accepting ready status. When Remote Control is enabled, verify a non-null `bridgeSessionId` in `~/.claude/sessions/<pid>.json`. Use [recycle.md](recycle.md) for successors and parked architects.

If Claude asks whether you trust the folder, relay the command’s one-line notice to the user. They answer in the indicated window. Leave the pane open, skip another start, and wait for the architect’s binding confirmation.
