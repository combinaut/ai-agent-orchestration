use crate::{domain::setup::Error, external::setup::uninstall::Plan};
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[derive(clap::Args)]
pub(super) struct Uninstall {
    /// Remove the installation without prompting.
    #[arg(long)]
    yes: bool,
    /// Also remove the data directory at ~/.orch.
    #[arg(long)]
    delete_data: bool,
}

fn confirm(prompt: &str) -> io::Result<bool> {
    print!("{prompt} [y/N] ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

impl Uninstall {
    pub(super) fn run(self) -> ExitCode {
        self.execute().map_or_else(
            |e| super::report_error(ExitCode::FAILURE, e),
            |()| ExitCode::SUCCESS,
        )
    }

    fn execute(self) -> Result<(), Error> {
        let Some(plan) = Plan::load()? else {
            println!("Nothing to uninstall.");
            return Ok(());
        };
        println!("Orch will check these items for removal");
        for item in plan.items() {
            println!("  {item}");
        }
        if self.delete_data {
            println!("  Data and backups in ~/.orch");
        }
        if !self.yes && !confirm("Uninstall orch?")? {
            return Ok(());
        }
        let delete =
            self.delete_data || (!self.yes && confirm("Also delete your data (~/.orch)?")?);
        if plan.skips_services() {
            println!("{}", crate::domain::setup::WATCHER_HOME_NOTICE);
        }
        let kept = plan.remove(delete)?;
        if kept.is_empty() {
            println!("Uninstalled orch.");
        }
        for reason in kept {
            println!("Kept {reason}");
        }
        Ok(())
    }
}
