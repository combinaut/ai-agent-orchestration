pub(super) mod sidebar;
use super::{Page, Row};
use crate::domain::settings::settings;

const STATUSLINE: &[(&str, &str, &str)] = &[("Status line", "statusline.blocks", "blocks")];
const PANELS: &[(&str, &str, &str)] = &[
    ("To-do list", "herdr.todo_popup", "popup (prefix+t)"),
    ("To-do list", "herdr.todo_pane", "pane beside Coordinator"),
    ("AI usage", "herdr.usage_popup", "popup (prefix+shift+u)"),
    ("AI usage", "herdr.usage_auto_refresh", "auto refresh"),
    ("AI usage", "herdr.quota_popup", "quota warning"),
    #[cfg(feature = "remote")]
    (
        "Other popups",
        "herdr.remote_popup",
        "Remote (prefix+shift+m)",
    ),
    ("Other popups", "herdr.update_popup", "new version"),
];
const MODELS: &[(&str, &str, &str)] = &[
    ("Tools", "providers.enabled", "enabled"),
    ("Claude", "providers.claude", "tiers"),
    ("Claude", "models.coordinator", "coordinator"),
    ("Claude", "models.architect", "architect"),
    ("Claude", "models.coordinator_effort", "coordinator effort"),
    ("Claude", "models.architect_effort", "architect effort"),
    ("Claude", "models.worker_effort", "worker effort"),
    ("Claude", "models.reviewer_effort", "reviewer effort"),
    ("Codex", "models.codex_worker", "worker"),
    (
        "Codex",
        "models.codex_worker_reasoning_effort",
        "worker effort",
    ),
    ("Codex", "models.codex_smart", "smart"),
    (
        "Codex",
        "models.codex_smart_reasoning_effort",
        "smart effort",
    ),
    (
        "Codex",
        "models.codex_review_reasoning_effort",
        "review effort",
    ),
    ("Gemini", "models.gemini_worker", "worker"),
    ("Gemini", "models.gemini_smart", "smart"),
    ("Pi", "models.pi_worker", "worker"),
    ("Pi", "models.pi_smart", "smart"),
    ("Pi", "models.pi_models", "models"),
    ("Cursor", "models.cursor_worker", "worker"),
    ("Cursor", "models.cursor_smart", "smart"),
];
const SOURCECONTROL: &[(&str, &str, &str)] = &[
    ("Pull requests", "pr.author", "author"),
    ("Pull requests", "pr.since", "since"),
    (
        "Pull requests",
        "pr.bot_reviewer_login",
        "bot_reviewer_login",
    ),
    ("PR tabs", "pr_tabs.org", "org"),
    ("PR tabs", "pr_tabs.default_repo", "default_repo"),
    ("PR tabs", "pr_tabs.repos", "repos"),
    ("PR tabs", "pr_tabs.open_all", "open_all"),
    ("PR tabs", "pr_tabs.terminal_app", "terminal_app"),
    ("Audits", "audit.packs_max", "packs_max"),
    ("Audits", "audit.worktrees_max", "worktrees_max"),
    ("Audits", "audit.page_prs", "page_prs"),
    ("Audits", "audit.page_nodes", "page_nodes"),
    ("Legacy check", "legacy.scans_max", "scans_max"),
    ("Legacy check", "legacy.reads_max", "reads_max"),
    ("Legacy check", "legacy.map_repo", "map_repo"),
];

const ADVANCED: &[(&str, &str, &str)] = &[
    ("Workers", "workers.ask_timeout_s", "ask_timeout_s"),
    ("Workers", "workers.wait_s", "wait_s"),
    ("Workers", "workers.wait_repeat_s", "wait_repeat_s"),
    ("Workers", "workers.idle_s", "idle_s"),
    ("Recycle", "recycle.tokens", "tokens"),
    (
        "Recycle",
        "recycle.worker_soft_tokens",
        "worker_soft_tokens",
    ),
    (
        "Recycle",
        "recycle.worker_hard_tokens",
        "worker_hard_tokens",
    ),
    (
        "Recycle",
        "recycle.worker_ask_timeout_s",
        "worker_ask_timeout_s",
    ),
    ("Recycle", "recycle.pct", "pct"),
    ("Recycle", "recycle.park_idle", "park_idle"),
    ("Heavy slots", "heavy_slots.max", "max"),
    ("Heavy slots", "heavy_slots.dir", "dir"),
    ("Heavy slots", "heavy_slots.kill_grace", "kill_grace"),
    ("Heavy slots", "heavy_slots.long_run", "long_run"),
    ("Review", "review.finalize_commands", "finalize_commands"),
    ("Review", "review.finalize_comment", "finalize_comment"),
    (
        "Review",
        "review.attribution_trailer",
        "attribution_trailer",
    ),
    ("Watchers", "watchers.service", "service"),
    ("Watchers", "watchers.pr_scope", "pr_scope"),
    ("Watchers", "watchers.worker_model", "worker_model"),
    ("Watchers", "watchers.primary_repo", "primary_repo"),
    ("Watchers", "watchers.path", "path"),
    ("Watchers", "watchers.closed_dir", "closed_dir"),
    ("Herdr connection", "herdr.bin", "program"),
    ("Herdr connection", "herdr.socket", "socket"),
    ("Architects", "remote_control.architects", "remote control"),
    ("Architects", "architects.idle_s", "idle_s"),
    ("Remote", "remote.stay_signed_in", "stay signed in"),
    (
        "File locations",
        "user_todo.status_dir",
        "to-do status folder",
    ),
    ("File locations", "user_todo.output", "to-do output file"),
    ("File locations", "user_todo.state", "to-do state file"),
    ("File locations", "user_questions.dir", "questions folder"),
    ("Alerts", "alerts.escalate_ratio", "escalate_ratio"),
    ("Alerts", "alerts.digest_s", "digest_s"),
    ("Alerts", "alerts.quiet_s", "quiet_s"),
    ("Resource hogs", "hog.gb", "gb"),
    ("Resource hogs", "hog.git_gb", "git_gb"),
    ("Resource hogs", "hog.git_age_s", "git_age_s"),
    ("Host", "host.pressure_min_pct", "pressure_min_pct"),
    ("Host", "host.swap_max_mb", "swap_max_mb"),
    ("Host", "host.procs_max", "procs_max"),
    ("Host", "host.files_max", "files_max"),
    ("Host", "host.load_max", "load_max"),
    ("Install", "install.repo_path", "repo_path"),
    ("Install", "install.env", "env"),
    ("Doctor", "doctor.ai", "ai"),
    ("Doctor", "doctor.timeout_s", "timeout_s"),
];
const ORDER: &[(&str, &str, &str)] = &[
    (
        "Order & colours",
        "architects.name_format",
        "Architect name",
    ),
    (
        "Order & colours",
        "architects.name_separator",
        "Name separator",
    ),
];
pub(super) fn rows() -> Vec<Row> {
    [
        (Page::Order, ORDER),
        (Page::Status, STATUSLINE),
        (Page::Panels, PANELS),
        (Page::Models, MODELS),
        (Page::SourceControl, SOURCECONTROL),
        (Page::Advanced, ADVANCED),
    ]
    .into_iter()
    .flat_map(|(page, items)| {
        items.iter().filter_map(move |&(section, key, name)| {
            let setting = settings().find(|s| s.key == key)?;
            Some(Row {
                page,
                section,
                setting,
                name,
            })
        })
    })
    .collect()
}
