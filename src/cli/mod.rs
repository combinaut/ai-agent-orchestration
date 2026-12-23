mod agents;
mod architect;
mod gate;
mod github;
mod guard;
mod open_work;
mod pane;
mod pr_tabs;
mod reviews;
mod sidebar;
mod slot;
mod statusline;
mod sweep;
mod todo;
mod watch;
mod worker;
use clap::{CommandFactory, Parser, Subcommand};
use std::{ffi::OsString, fmt::Display, process::ExitCode};
mod doctor;
mod legacy;
mod setup;
mod uninstall;
mod update;
const USAGE_ERROR: u8 = 2;
const CANNOT_CREATE: u8 = 73;

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Session(agents::Session),
    Update {
        #[command(subcommand)]
        action: Option<update::Action>,
    },
    Guard(guard::Options),
    /// List agents with workspace owners and roles.
    Agents,
    /// Shares the machine's places for heavy jobs
    #[command(disable_help_flag = true)]
    Slot {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Control the Herdr Agents panel.
    Sidebar {
        action: sidebar::Action,
    },
    /// Render Claude prompt metadata from stdin.
    Statusline,
    /// Open, hide or close a user question.
    #[command(disable_help_flag = true)]
    #[command(alias = "ask-user-question")]
    Ask {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Respond to the current Herdr quota alert.
    Quota {
        /// Display the alert on this terminal.
        #[arg(long)]
        popup: bool,
    },
    /// Open AI usage or print weekly usage and closed session costs.
    #[command(disable_help_flag = true)]
    Usage {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    #[command(flatten)]
    Todo(todo::Command),
    #[command(hide = true)]
    DoctorBatch,
    #[command(hide = true)]
    QuestionFinish {
        path: std::path::PathBuf,
        digest: String,
        when: Option<jiff::Timestamp>,
    },
    /// Inspect the installation and suggest fixes.
    Doctor(doctor::Args),
    /// Map legacy files or scan a pull request.
    Legacy {
        #[command(subcommand)]
        action: legacy::Action,
    },
    /// Install, update, repair or preview the kit.
    Setup(setup::Setup),
    /// Remove installed integrations and optionally delete orch data.
    Uninstall(uninstall::Uninstall),
    /// Open an interactive terminal popup.
    Popup {
        #[command(subcommand)]
        page: Popup,
    },
    /// Run a background watcher.
    Watch(watch::Options),
    Reviews(reviews::Reviews),
    #[command(subcommand)]
    Gate(gate::Gate),
    #[command(subcommand)]
    Sweep(sweep::Sweep),
    /// Inspect open workspaces and repositories.
    #[command(subcommand)]
    OpenWork(open_work::Action),
    /// Coordinate GitHub CLI requests.
    #[command(subcommand)]
    Github(github::Github),
    /// Serve Chrome PR tabs.
    #[command(subcommand)]
    PrTabs(pr_tabs::Action),
    /// Manage panes.
    #[command(subcommand)]
    Pane(pane::Pane),
    /// Manage workers.
    #[command(subcommand)]
    Worker(worker::Worker),
    /// Start and name architects.
    #[command(subcommand)]
    Architect(architect::Architect),
    /// Publish or answer worker signals.
    #[command(subcommand)]
    Signal(signal::Signal),
    /// Print the resolved global settings.
    #[command(disable_help_flag = true)]
    Settings {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        files: Vec<String>,
    },
}
#[derive(Subcommand)]
enum Popup {
    Update {
        #[arg(long)]
        demo: bool,
    },
    /// Answer a Markdown question.
    Questions { path: std::path::PathBuf },
    /// Edit global settings.
    Settings(settings::PopupArgs),
}
mod agy;
mod entry;
mod settings;
mod signal;
mod usage;
pub(crate) use entry::dispatch;
pub use entry::run;
fn execute(command: Command) -> ExitCode {
    output::fence(&command).unwrap_or_else(|| route(command))
}
fn route(command: Command) -> ExitCode {
    match command {
        Command::Update { action } => panel(update::run(action)),
        Command::Guard(opts) => guard::run(opts),
        Command::Agents => agents::run(),
        Command::Session(action) => action.run(),
        Command::Slot { args } => slot_status(args),
        Command::Sidebar { action } => sidebar::run(action),
        Command::Statusline => statusline::run(),
        Command::Reviews(args) => reviews::run(&args),
        Command::Gate(action) => gate::run(&action),
        Command::Sweep(action) => sweep::run(&action),
        Command::PrTabs(action) => pr_tabs::run(&action),
        Command::Ask { args } => ask(&args),
        Command::QuestionFinish { path, digest, when } => {
            crate::external::questions::finish(&path, &digest, when)
        }
        Command::Popup { page } => page.run(),
        Command::Quota { .. } => panel(crate::tui::quota::run()),
        Command::Todo(command) => command.run().unwrap_or_else(|error| todo::report(&error)),
        Command::DoctorBatch => crate::external::doctor::batch::run(),
        Command::Doctor(args) => args.run(),
        Command::Legacy { action } => action.run(),
        Command::Watch(options) => watch::run(&options),
        Command::OpenWork(action) => open_work::run(action),
        Command::Github(action) => github::run(action),
        Command::Pane(action) => status("orch pane", pane::run(&action)),
        Command::Signal(action) => status("orch-signal", signal::run(action)),
        Command::Architect(action) => status("orch architect", architect::run(action)),
        Command::Worker(action) => status(&action.label(), worker::run(&action)),
        Command::Usage { args } => trailing(&args, usage::run),
        Command::Settings { files } => trailing(&files, settings::run),
        Command::Uninstall(command) => command.run(),
        Command::Setup(command) => command.execute(),
    }
}

use output::slot_status;
mod output;
use output::{
    ask, interactive, one_line, open, panel, parse_error, report_error, status, trailing,
};
