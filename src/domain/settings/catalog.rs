use super::schema::{Kind, Scope, Setting};

macro_rules! catalog {
    ($name:ident; $($(#[$attr:meta])* $scope:ident $key:literal => $env:ident, $kind:expr, $default:literal;)+) => {
        pub(super) const $name: &[Setting] = &[
            $($(#[$attr])* Setting { scope: Scope::$scope, key: $key, env: stringify!($env), kind: $kind, default: $default },)+
        ];
    };
}

catalog! { GENERAL;
    Global "architects.name_format" => ORCH_ARCHITECT_NAME_FORMAT, Kind::Text, "Architect::{name}";
    Global "architects.name_separator" => ORCH_ARCHITECT_NAME_SEPARATOR, Kind::Text, "::";
    Global "doctor.ai" => ORCH_DOCTOR_AI, Kind::Boolean, "1";
    Global "doctor.timeout_s" => ORCH_DOCTOR_TIMEOUT_S, Kind::Integer, "60";
    Global "statusline.blocks" => ORCH_STATUSLINE_BLOCKS, Kind::Blocks, "model,context,repo,worktree,branch,style,usage";
    Global "pr.author" => ORCH_PR_AUTHOR, Kind::Text, "";
    Global "pr.since" => ORCH_PR_SINCE, Kind::Text, "";
    Global "pr.bot_reviewer_login" => ORCH_BOT_REVIEWER_LOGIN, Kind::Text, "";
    Global "audit.packs_max" => ORCH_PACKS_MAX, Kind::Integer, "50";
    Global "audit.worktrees_max" => ORCH_WORKTREES_MAX, Kind::Integer, "40";
    Global "audit.page_prs" => ORCH_AUDIT_PAGE_PRS, Kind::Integer, "80";
    Global "audit.page_nodes" => ORCH_AUDIT_PAGE_NODES, Kind::Integer, "100";
    Global "legacy.scans_max" => ORCH_LEGACY_SCANS_MAX, Kind::Integer, "10";
    Global "legacy.reads_max" => ORCH_LEGACY_READS_MAX, Kind::Integer, "20";
    Global "legacy.map_repo" => ORCH_LEGACY_MAP_REPO, Kind::Path, "";
    Global "heavy_slots.max" => ORCH_HEAVY_SLOTS_MAX, Kind::Integer, "4";
    Global "heavy_slots.dir" => ORCH_HEAVY_SLOTS_DIR, Kind::Path, "";
    Global "heavy_slots.kill_grace" => ORCH_HEAVY_SLOTS_KILL_GRACE, Kind::Integer, "10";
    Global "heavy_slots.long_run" => ORCH_HEAVY_SLOTS_LONG_RUN, Kind::Integer, "1800";
    Global "providers.enabled" => ORCH_PROVIDERS, Kind::Providers, "";
    Global "providers.claude" => ORCH_CLAUDE_TIERS, Kind::Tiers, "haiku,sonnet,opus,fable";
    Global "models.coordinator" => ORCH_COORDINATOR_MODEL, Kind::Text, "claude-opus-5-6";
    Global "models.architect" => ORCH_ARCHITECT_MODEL, Kind::Text, "claude-opus-5-6";
    Global "models.coordinator_effort" => ORCH_COORDINATOR_EFFORT, Kind::Effort, "";
    Global "models.architect_effort" => ORCH_ARCHITECT_EFFORT, Kind::Effort, "";
    Global "models.worker_effort" => ORCH_WORKER_EFFORT, Kind::Effort, "";
    Global "models.reviewer_effort" => ORCH_REVIEWER_EFFORT, Kind::Effort, "";
}

catalog! { OPERATIONS;
    Global "remote_control.architects" => ORCH_REMOTE_CONTROL_ARCHITECTS, Kind::Boolean, "1";
    Global "remote.stay_signed_in" => ORCH_REMOTE_STAY_SIGNED_IN, Kind::Stay, "30 days";
    Global "recycle.tokens" => ORCH_RECYCLE_TOKENS, Kind::Integer, "300000";
    Global "recycle.worker_soft_tokens" => ORCH_WORKER_SOFT_TOKENS, Kind::Integer, "300000";
    Global "recycle.worker_hard_tokens" => ORCH_WORKER_HARD_TOKENS, Kind::Integer, "450000";
    Global "recycle.worker_ask_timeout_s" => ORCH_WORKER_ASK_TIMEOUT_S, Kind::Integer, "600";
    Global "recycle.pct" => ORCH_RECYCLE_PCT, Kind::Number, "55";
    Global "recycle.park_idle" => ORCH_PARK_IDLE, Kind::Boolean, "0";
    Global "install.repo_path" => ORCH_REPO_PATH, Kind::Path, "";
    Global "install.env" => ORCH_ENV, Kind::Text, "";
    Global "watchers.service" => ORCH_WATCHERS_SERVICE, Kind::Boolean, "1";
    Global "watchers.pr_scope" => ORCH_WATCHERS_PR_SCOPE, Kind::Text, "";
    Global "watchers.worker_model" => ORCH_WATCHERS_WORKER_MODEL, Kind::Text, "";
    Global "watchers.primary_repo" => ORCH_WATCHERS_PRIMARY_REPO, Kind::Text, "";
    Global "watchers.path" => ORCH_PATH, Kind::Paths, "~/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
    Global "watchers.closed_dir" => ORCH_CLOSED_DIR, Kind::Path, "";
    Global "herdr.bin" => ORCH_HERDR_BIN, Kind::Path, "";
    Global "herdr.socket" => ORCH_HERDR_SOCKET, Kind::Path, "";
    Global "herdr.todo_popup" => ORCH_HERDR_TODO_POPUP, Kind::Boolean, "1";
    Global "herdr.todo_pane" => ORCH_HERDR_TODO_PANE, Kind::Boolean, "1";
    Global "herdr.usage_popup" => ORCH_HERDR_USAGE_POPUP, Kind::Boolean, "1";
    Global "herdr.usage_auto_refresh" => ORCH_HERDR_USAGE_AUTO_REFRESH, Kind::Boolean, "1";
    #[cfg(feature = "remote")] Global "herdr.remote_popup" => ORCH_HERDR_REMOTE_POPUP, Kind::Boolean, "1";
    Global "herdr.update_popup" => ORCH_HERDR_UPDATE_POPUP, Kind::Boolean, "1";
    Global "herdr.quota_popup" => ORCH_HERDR_QUOTA_POPUP, Kind::Boolean, "1";
    Global "user_todo.status_dir" => ORCH_USER_TODO_STATUS_DIR, Kind::Path, "";
    Global "user_todo.output" => ORCH_USER_TODO_OUTPUT, Kind::Path, "";
    Global "user_todo.state" => ORCH_USER_TODO_STATE, Kind::Path, "";
    Global "user_questions.dir" => ORCH_USER_QUESTIONS_DIR, Kind::Path, "";
    Global "host.pressure_min_pct" => ORCH_HOST_PRESSURE_MIN_PCT, Kind::Number, "20";
    Global "host.swap_max_mb" => ORCH_HOST_SWAP_MAX_MB, Kind::Number, "1024";
    Global "host.procs_max" => ORCH_HOST_PROCS_MAX, Kind::Number, "1300";
    Global "host.files_max" => ORCH_HOST_FILES_MAX, Kind::Number, "150000";
    Global "host.load_max" => ORCH_HOST_LOAD_MAX, Kind::Number, "40";
    Global "alerts.escalate_ratio" => ORCH_ALERT_ESCALATE_RATIO, Kind::Number, "1.5";
    Global "alerts.digest_s" => ORCH_ALERT_DIGEST_S, Kind::Integer, "1800";
    Global "alerts.quiet_s" => ORCH_ALERT_QUIET_S, Kind::Integer, "1800";
    Global "hog.gb" => ORCH_HOG_GB, Kind::Number, "3";
    Global "hog.git_gb" => ORCH_HOG_GIT_GB, Kind::Number, "2";
    Global "hog.git_age_s" => ORCH_HOG_GIT_AGE_S, Kind::Integer, "180";
    Global "workers.ask_timeout_s" => ORCH_ASK_TIMEOUT_S, Kind::Integer, "1800";
    Global "workers.wait_s" => ORCH_WAIT_S, Kind::Number, "600";
    Global "workers.wait_repeat_s" => ORCH_WAIT_REPEAT_S, Kind::Number, "1800";
    Global "workers.idle_s" => ORCH_WORKER_IDLE_S, Kind::Integer, "7200";
    Global "architects.idle_s" => ORCH_ARCHITECT_IDLE_S, Kind::Integer, "1800";
    Global "pr_tabs.org" => ORCH_PR_TABS_ORG, Kind::Text, "";
    Global "pr_tabs.default_repo" => ORCH_PR_TABS_DEFAULT_REPO, Kind::Text, "";
    Global "pr_tabs.repos" => ORCH_PR_TABS_REPOS, Kind::List(','), "";
    Global "pr_tabs.open_all" => ORCH_PR_TABS_OPEN_ALL, Kind::Text, "";
    Global "pr_tabs.terminal_app" => ORCH_PR_TABS_TERMINAL_APP, Kind::Text, "";
    Repo "guard.big_repo" => ORCH_BIG_REPO, Kind::Boolean, "0";
    Repo "audit.merge_gate_checks" => ORCH_MERGE_GATE_CHECKS, Kind::List('|'), "";
    Repo "review.acceptance_gate" => ORCH_REVIEW_ACCEPTANCE_GATE, Kind::Boolean, "1";
    Shared "review.finalize_commands" => ORCH_REVIEW_FINALIZE_COMMANDS, Kind::List('|'), "/finalize-sweep";
    Shared "review.finalize_comment" => ORCH_REVIEW_FINALIZE_COMMENT, Kind::Boolean, "1";
    Global "review.attribution_trailer" => ORCH_REVIEW_ATTRIBUTION_TRAILER, Kind::Boolean, "1";
    Repo "legacy.scan" => ORCH_LEGACY_SCAN, Kind::Boolean, "0";
    Repo "legacy.rules" => ORCH_LEGACY_RULES, Kind::Rules, "[]";
    Repo "legacy.exempt" => ORCH_LEGACY_EXEMPT, Kind::List(' '), "";
    Repo "focus.pattern" => ORCH_FOCUS_PATTERN, Kind::Text, "";
    Repo "focus.architect" => ORCH_FOCUS_ARCHITECT, Kind::Text, "";
    Personal "pi.deepseek" => ORCH_PI_DEEPSEEK, Kind::Boolean, "0";
}
