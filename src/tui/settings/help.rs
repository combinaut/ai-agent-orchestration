macro_rules! descriptions {
    ($($key:literal => ($text:literal, $effect:ident),)*) => {
        pub(super) fn help(key: &str) -> (&'static str, &'static str) {
            match key {
                $($key => ($text, $effect),)*
                _ => ("", ""),
            }
        }
    };
}

descriptions! {
    "architects.name_format" => ("Use {name} once in the name shown for new architects.", SESSION),
    "architects.name_separator" => ("Separates the parts of an architect name.", SESSION),
    "herdr.todo_popup" => (
        "Enables the keyboard shortcut for opening your to-do list in a popup.",
        INSTALL
    ),
    "herdr.todo_pane" => ("Shows your to-do list beside the Coordinator.", COORDINATOR),
    "herdr.usage_popup" => (
        "Enables the keyboard shortcut for opening the AI usage popup.",
        INSTALL
    ),
    "herdr.usage_auto_refresh" => (
        "Refreshes AI usage automatically in the background and while the popup is open. \
         Quota alerts (herdr.quota_popup) probe independently.",
        USAGE
    ),
    "herdr.quota_popup" => (
        "Warns when a weekly or 5-hour AI quota is below 25% and may run out before reset.",
        WATCHER_POPUP
    ),
    "herdr.remote_popup" => ("Enables the Remote popup and its keyboard shortcut.", INSTALL),
    "herdr.update_popup" => (
        "Shows a popup when a new orchestrator version is ready.",
        WATCHER_POPUP
    ),
    "providers.enabled" => ("Chooses which agent providers can run workers.", SESSION),
    "providers.claude" => ("Chooses which Claude tiers workers can use.", SESSION),
    "models.coordinator" => ("Chooses the Coordinator's model.", SESSION),
    "models.architect" => ("Chooses the architects' model.", SESSION),
    "models.coordinator_effort" => ("Sets the Coordinator's reasoning effort.", SESSION),
    "models.architect_effort" => ("Sets the architects' reasoning effort.", SESSION),
    "models.worker_effort" => ("Sets reasoning effort for Claude workers.", SESSION),
    "models.reviewer_effort" => ("Sets reasoning effort for Claude reviewers.", SESSION),
    "models.codex_worker" => ("Chooses the Codex model for routine work.", SESSION),
    "models.codex_worker_reasoning_effort" => (
        "Sets reasoning effort for Codex workers on routine tasks.",
        SESSION
    ),
    "models.codex_smart" => ("Chooses the Codex model for complex work.", SESSION),
    "models.codex_smart_reasoning_effort" => (
        "Sets reasoning effort for Codex workers on complex tasks.",
        SESSION
    ),
    "models.codex_review_reasoning_effort" => (
        "Sets reasoning effort for Codex reviewers.",
        SESSION
    ),
    "models.gemini_worker" => ("Chooses the Gemini model for routine work.", SESSION),
    "models.gemini_smart" => ("Chooses the Gemini model for complex work.", SESSION),
    "models.pi_worker" => ("Chooses the Pi model for routine work.", SESSION),
    "models.pi_smart" => ("Chooses the Pi model for complex work.", SESSION),
    "models.pi_models" => ("Adds more Pi models to the choices for a task.", RUN),
    "models.cursor_worker" => ("Chooses the Cursor model for routine work.", SESSION),
    "models.cursor_smart" => ("Chooses the Cursor model for complex work.", SESSION),
    "herdr.bin" => ("Sets the location of the Herdr executable.", SERVICES),
    "herdr.socket" => ("Sets the connection used to talk to Herdr.", INSTALL),
    "remote_control.architects" => ("Enables Remote Control for architect sessions.", SESSION),
    "remote.stay_signed_in" => (
        "Sets how long a phone without use stays signed in to orch remote, in builds that have it.",
        LIVE
    ),
    "user_todo.status_dir" => ("Sets the folder the to-do list reads for work status.", BOTH),
    "user_todo.output" => ("Sets where the to-do list is written.", BOTH),
    "user_todo.state" => ("Sets where the to-do list stores its state.", BOTH),
    "user_questions.dir" => ("Sets the folder where worker questions are stored.", BOTH),
    "doctor.ai" => ("Offers AI advice in the Doctor page.", RUN),
    "doctor.timeout_s" => ("Limits how long Doctor waits for AI advice.", RUN),
    "statusline.blocks" => ("Chooses which blocks the status line shows and in what order.", RUN),
    "pr.author" => ("Identifies the account used by the audit and acceptance gate.", SERVICES),
    "pr.since" => ("Sets the earliest update date for pull requests in the audit.", WATCHER),
    "pr.bot_reviewer_login" => ("Chooses which review bot can trigger an alert.", WATCHER),
    "audit.packs_max" => ("Sets the Git pack file count that triggers an alert.", WATCHER),
    "audit.worktrees_max" => ("Sets the Git worktree count that triggers an alert.", WATCHER),
    "audit.page_prs" => ("Sets the number of pull requests per search page.", WATCHER),
    "audit.page_nodes" => ("Sets the page size for nested query results.", WATCHER),
    "legacy.scans_max" => (
        "Limits how many pull requests each audit checks for legacy code.",
        WATCHER
    ),
    "legacy.reads_max" => (
        "Limits extra file reads when scanning a pull request for legacy code.",
        BOTH
    ),
    "legacy.map_repo" => ("Chooses the checkout used to build the daily legacy code map.", INSTALL),
    "heavy_slots.max" => ("Limits how many heavy jobs can run at once.", ALL),
    "heavy_slots.dir" => ("Sets the folder that tracks active heavy jobs.", BOTH),
    "heavy_slots.kill_grace" => ("Sets how long a stopped job has to exit on its own.", RUN),
    "heavy_slots.long_run" => ("Sets how long a heavy job can run before raising an alert.", RUN),
    "recycle.tokens" => ("Sets how many tokens trigger a fresh session.", WATCHER_SESSION),
    "recycle.worker_soft_tokens" => (
        "Sets when a worker is asked to find a point to restart.",
        BOTH
    ),
    "recycle.worker_hard_tokens" => ("Sets the upper token limit for a worker session.", BOTH),
    "recycle.worker_ask_timeout_s" => (
        "Sets how long to wait for a worker to give a restart point.",
        BOTH
    ),
    "recycle.pct" => (
        "Sets the context limit for restarting sessions when token counts are unavailable.",
        ALL
    ),
    "recycle.park_idle" => ("Parks architects that have no active work.", SESSION),
    "install.repo_path" => ("Chooses the orchestrator checkout to install and update.", INSTALL),
    "install.env" => ("Chooses which environment integration to install.", INSTALL),
    "watchers.service" => ("Runs watchers as background services.", INSTALL),
    "watchers.pr_scope" => ("Chooses which GitHub pull requests the watchers search.", BOTH),
    "watchers.worker_model" => ("Sets the model label shown in dispatch records.", BOTH),
    "watchers.primary_repo" => ("Sets the main repository shown in dispatch records.", BOTH),
    "watchers.path" => (
        "Sets where background services and the Chrome host look for commands.",
        INSTALL
    ),
    "watchers.closed_dir" => ("Sets the folder that tracks intentionally closed panes.", RUN),
    "host.pressure_min_pct" => ("Sets the free memory percentage that triggers an alert.", WATCHER),
    "host.swap_max_mb" => ("Sets how much swap use triggers an alert.", WATCHER),
    "host.procs_max" => ("Sets the process count that triggers an alert.", WATCHER),
    "host.files_max" => ("Sets the open file count that triggers an alert.", WATCHER),
    "host.load_max" => ("Sets the system load that triggers an alert.", WATCHER),
    "alerts.escalate_ratio" => (
        "Sets how much a problem must grow before its alert escalates.",
        WATCHER
    ),
    "alerts.digest_s" => ("Sets how often the feed summarizes active alerts.", WATCHER),
    "alerts.quiet_s" => (
        "Sets how long a problem must stay clear before the feed reports it.",
        WATCHER
    ),
    "hog.gb" => ("Sets the process memory use that triggers an alert.", WATCHER),
    "hog.git_gb" => ("Sets the Git process memory use that triggers an alert.", WATCHER),
    "hog.git_age_s" => ("Sets how long a Git process can run before raising an alert.", WATCHER),
    "workers.ask_timeout_s" => ("Sets how long a worker waits for an answer.", RUN),
    "workers.wait_s" => (
        "Sets how long a worker can be idle or done before the first waiting alert.",
        WATCHER
    ),
    "workers.wait_repeat_s" => ("Sets how often waiting and failed-answer alerts repeat.", WATCHER),
    "workers.idle_s" => (
        "Sets how long a worker without an open pull request can sit idle before an alert.",
        WATCHER
    ),
    "architects.idle_s" => (
        "Sets how long a tagged architect can sit idle or done before an alert goes to \
         the Coordinator.",
        WATCHER
    ),
    "pr_tabs.org" => ("Chooses the organization for the PR Tabs extension.", RUN),
    "pr_tabs.default_repo" => ("Chooses the default repository for pull request numbers.", RUN),
    "pr_tabs.repos" => ("Chooses which repositories can be opened by pull request number.", RUN),
    "pr_tabs.open_all" => ("Sets the search used by the Open all button.", RUN),
    "pr_tabs.terminal_app" => (
        "Chooses which terminal app opens when you jump to a pane from PR Tabs.",
        RUN
    ),
    "review.finalize_commands" => (
        "Chooses the checks workers run before handing off a pull request.",
        RUN_SESSION
    ),
    "review.finalize_comment" => ("Posts review sweep findings on the pull request.", SESSION),
    "review.attribution_trailer" => (
        "Ends sweep comments, review bodies and inline comments with the attribution line.",
        RUN_SESSION
    ),
}
const LIVE: &str = "A shorter time counts at once, a longer one from the next use on.";
const RUN: &str = "Takes effect on the next run.";
const SESSION: &str = "Takes effect when the session starts or recycles.";
const WATCHER: &str = "Takes effect after the watchers restart.";
const BOTH: &str = "Takes effect on the next run and after the watchers restart.";
const INSTALL: &str = "Takes effect after you run orch setup again.";
const WATCHER_POPUP: &str =
    "Takes effect after the watchers restart. Run orch setup if you enable this popup.";
const SERVICES: &str = "Takes effect on the next run and for services after reinstalling.";
const USAGE: &str = "Applies when the popup opens and \
    on the running usage watcher's next pass. Reinstall to register or remove the service.";
const WATCHER_SESSION: &str = "Takes effect after watcher restart and session recycle.";
const RUN_SESSION: &str = "Takes effect on the next run and at session recycle.";
const ALL: &str = "Takes effect on the next run, watcher restart or session recycle.";
const COORDINATOR: &str = "Takes effect after Apply or at the next Coordinator start or recycle.";
