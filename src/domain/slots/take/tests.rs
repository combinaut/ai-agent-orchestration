mod admission;
mod cleanup;
mod startup;
mod supervision;

use super::super::testing::{World, request};
use super::SlotError;

fn take(world: &World, wait: u64) -> Result<u8, SlotError> {
    let no_warning = |warning| panic!("{warning}");
    world.slots().take(&request(wait), world, no_warning)
}

fn assert_free(world: &World) {
    assert_eq!(world.slot("a-job"), None);
    assert_eq!(world.note("a-job"), None);
    assert_eq!(world.start_of("a-job"), None);
    assert!(!world.is_locked());
}
mod contention;
mod leases;
