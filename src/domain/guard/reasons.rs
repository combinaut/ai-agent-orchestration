pub(super) const PUSH: &str = "Never push to main/master; open a PR (see .ai/git-workflow.md).";
pub(super) const ATTR: &str = "No AI attribution in commits, PR titles or PR bodies (global + .ai/git-workflow.md); remove the trailer and retry.";
pub(super) const GITHUB_WRITE_OPTION: &str = "The GitHub write helper accepts only --timeout before gh arguments; remove the unknown wrapper option and retry.";
pub(super) const FILE_TOO_LARGE: &str =
    "Message/body file is too large to check safely; use a smaller file or remove the file input.";
pub(super) const FILE_NONREGULAR: &str =
    "Message/body file is not a regular file; use a regular file input.";
pub(super) const BIG_REPO: &str =
    "No git grep in a configured big repo. Use rg scoped to the directories you need.";
pub(super) const BIG_REPO_BATCH: &str = "No whole-tree cat-file batch read in a configured big repo. Use rg scoped to the directories you need.";
pub(super) const SEARCH_ROOT: &str = "Do not search a whole-machine root. Search a named project directory, or use the known helpers: orch-signal and github-write are on PATH.";
pub(super) const PI: &str = "pi starts only through ~/.claude/coordinator/pi-start.sh <name> <pane> <worker|smart|provider/model-id from ORCH_PI_MODELS>; DeepSeek is off unless the repo opted in, and a live pi never switches model.";
pub(super) const CODEX: &str = "A raw codex start may not carry --dangerously-bypass-hook-trust, --dangerously-bypass-approvals-and-sandbox, --yolo, --full-auto, --approve-for-me, -a/--ask-for-approval, -s/--sandbox, --add-dir, -p/--profile, --disable hooks, -c/--config keys starting sandbox, approval, permissions, default_permissions, profiles or hooks, or a $ or backtick in its agent arguments; start a bypassed Codex worker with ~/.claude/coordinator/codex-start.sh <name> <pane> <worker|smart>.";
pub(super) const BROAD_KILL: &str = "feedback_never_pkill_f + reference_macos_pkill_options_after_pattern: never use pkill or feed pgrep -f into kill; stop only your own PID with kill -TERM <pid> (or your slot pidfile).";
pub(super) const PRINTF_TOO_LARGE: &str = "printf output run by a shell is too large to check safely; write it to a file with a smaller format or remove the pipe to a shell.";
pub(super) const SCRIPT_TOO_LARGE: &str = "script text run by a shell is more than 64 KB, too large to check safely; split the script or run a smaller file.";
pub(super) const PANE_TOO_LARGE: &str = "printf output typed into a pane is more than 64 KB, too large to check safely; send a smaller text.";
pub(super) const CURSOR: &str = "Cursor starts only through ~/.claude/coordinator/cursor-start.sh <name> <pane> <worker|smart>; the provider and model come from settings.";
pub(super) const AGY: &str = "agy (Gemini) starts only through ~/.claude/coordinator/gemini-start.sh <name> <pane> <worker|smart> <report-dir> [--add-dir <directory>]...; the model comes from settings, and a raw agy start or an agy bypass flag is denied.";

pub(super) const STASH: &str = "feedback_never_stash_in_a_worktree: stash is shared; edit the specific file and restore it with git checkout -- <path>.";
pub(super) const SHALLOW: &str = "feedback_never_depth_fetch_in_shared_repo: do not change shared shallow history; git init a separate scratch repository for depth-limited fetches.";
pub(super) const KILLALL: &str = "feedback_never_broad_pkill_dev_instance: no broad dev-server process-name kills; use kill on your own PID or slot pidfile.";
