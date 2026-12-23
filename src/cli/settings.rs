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

pub(super) fn run(args: &[String]) -> ExitCode {
    if args == ["--open-popup"] {
        return super::open("settings");
    }
    if let [flag, page] = args
        && flag == "--open-popup"
    {
        return open_page(page);
    }
    let mut warnings = Vec::new();
    let result = match args {
        [verb, dir] if verb == "repo" => {
            settings::repository(std::path::Path::new(dir), &mut warnings)
        }
        _ => settings::global(args, &mut warnings),
    };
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
