use std::time::SystemTime;

use clap::Subcommand;

use crate::domain::slots::{self, SlotError};
use crate::external::files::{SlotFolder, slot_settings};
use crate::external::machine::Machine;

#[derive(Subcommand)]
pub(super) enum SlotCommand {
    /// Shows every slot with its pid, age, note and state
    List,
}

pub(super) fn run(command: &SlotCommand) -> Result<(), SlotError> {
    let (settings, warning) = slot_settings::load()?;
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
    let folder = SlotFolder::new(settings.dir);
    match command {
        SlotCommand::List => {
            for line in slots::list(&folder.entries()?, &Machine, SystemTime::now()) {
                println!("{line}");
            }
        }
    }
    Ok(())
}
