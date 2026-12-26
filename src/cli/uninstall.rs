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
    /// Restore the shell and Python kit and save current work separately.
    #[arg(long, hide = true, conflicts_with = "delete_data")]
    restore_legacy: bool,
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
            if let Some(saved) = Plan::finish_archive()? {
                println!(
                    "Restored the old kit. Current work saved in {}.",
                    saved.display()
                );
            } else {
                println!("Nothing to uninstall.");
            }
            return Ok(());
        };
        if self.restore_legacy && !plan.has_legacy() {
            return Err(Error::Refused("No previous kit was recorded.".into()));
        }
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
        self.finish(plan)
    }

    fn finish(&self, plan: Plan) -> Result<(), Error> {
        let restore = self.restore_legacy
            || (!self.yes
                && !self.delete_data
                && plan.has_legacy()
                && confirm("Restore the old kit and save your current work separately?")?);
        let delete = self.delete_data
            || (!self.yes && !restore && confirm("Also delete your data (~/.orch)?")?);
        if plan.skips_services() {
            println!("{}", crate::domain::setup::WATCHER_HOME_NOTICE);
        }
        let brew = crate::external::update::is_homebrew();
        let kept = if restore {
            let (saved, kept) = plan.restore()?;
            println!(
                "Restored the old kit. Current work saved in {}.",
                saved.display()
            );
            kept
        } else {
            plan.remove(delete)?
        };
        if brew {
            println!("To remove the Homebrew binary, run brew uninstall orch.");
        } else if kept.is_empty() {
            println!("Uninstalled orch.");
        }
        for reason in kept {
            println!("Kept {reason}");
        }
        Ok(())
    }
}
