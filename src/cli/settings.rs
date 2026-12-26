use crate::{
    SettingsError,
    external::settings,
    tui::settings::{Page, START_PAGE_ENV},
};
use std::process::ExitCode;

#[derive(clap::Args)]
pub(super) struct PopupArgs {
    /// Open this settings page.
    page: Option<String>,
    /// Open this settings page by name.
    #[arg(long = "page", alias = "tab", conflicts_with = "page")]
    named_page: Option<String>,
}

impl PopupArgs {
    pub(super) fn run(self) -> ExitCode {
        let name = self
            .page
            .or(self.named_page)
            .or_else(|| std::env::var(START_PAGE_ENV).ok());
        match name.as_deref().map(Page::named).transpose() {
            Ok(page) => super::output::popup(page),
            Err(error) => super::output::report_error(ExitCode::from(SettingsError::STATUS), error),
        }
    }
}

const HELP: &str = "\
usage: orch settings [-h] [--open-popup [PAGE]] [FILE]
       orch settings repo <DIR>

Print resolved global settings or repository settings.

options:
  -h, --help            show this help message and exit
  --open-popup [PAGE]   open the settings popup, optionally on PAGE";

const REPO_HELP: &str = "\
usage: orch settings repo [-h] <DIR>

Print resolved repository settings for DIR.";

pub(super) fn run(args: &[String]) -> ExitCode {
    let name = super::entry::command_name("orch-settings", "orch settings");
    if matches!(args, [flag] if matches!(flag.as_str(), "-h" | "--help")) {
        println!("{}", HELP.replace("orch settings", name));
        return ExitCode::SUCCESS;
    }
    if args == ["--open-popup"] {
        return super::open("settings");
    }
    if let [flag, page] = args
        && flag == "--open-popup"
    {
        return open_page(page);
    }
    if args.first().map(String::as_str) == Some("repo") {
        return run_repo(&args[1..]);
    }
    let mut warnings = Vec::new();
    finish(settings::global(args, &mut warnings), warnings)
}

fn run_repo(args: &[String]) -> ExitCode {
    let name = super::entry::command_name("orch-settings", "orch settings");
    if matches!(args, [flag] if matches!(flag.as_str(), "-h" | "--help")) {
        println!("{}", REPO_HELP.replace("orch settings", name));
        return ExitCode::SUCCESS;
    }
    let [dir] = args else {
        eprintln!("ERROR: usage: {name} repo <DIR>");
        return ExitCode::from(SettingsError::STATUS);
    };
    let mut warnings = Vec::new();
    finish(
        settings::repository(std::path::Path::new(dir), &mut warnings),
        warnings,
    )
}

fn finish(result: crate::domain::settings::Result<String>, warnings: Vec<String>) -> ExitCode {
    for warning in warnings {
        eprintln!("WARNING: {}", settings::one_line(&warning));
    }
    match result {
        Ok(lines) => {
            print!("{lines}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ERROR: {error}");
            ExitCode::from(SettingsError::STATUS)
        }
    }
}

fn open_page(name: &str) -> ExitCode {
    let page = match Page::named(name) {
        Ok(page) => page,
        Err(error) => {
            return super::output::report_error(ExitCode::from(SettingsError::STATUS), error);
        }
    };
    let assignment = format!("{START_PAGE_ENV}={}", page.title());
    super::output::panel(
        crate::external::popup::open_with("settings", Some(&assignment))
            .map(|()| ExitCode::SUCCESS),
    )
}
