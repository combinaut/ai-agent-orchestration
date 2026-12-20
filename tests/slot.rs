//! Checks `orch slot` with real jobs, next to the old heavy-slot.

#[path = "slot/admission.rs"]
mod admission;
#[path = "slot/compatibility.rs"]
mod compatibility;
#[path = "slot/jobs.rs"]
mod jobs;
#[path = "slot/sandbox.rs"]
mod sandbox;
#[path = "slot/signals.rs"]
mod signals;
mod support;
#[path = "slot/taker.rs"]
mod taker;
