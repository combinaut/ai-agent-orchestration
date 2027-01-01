pub(crate) mod agents;
pub(crate) mod chat;
mod device;
mod event;
mod json;
mod limits;
pub(crate) mod machine;
#[cfg(test)]
#[expect(dead_code, reason = "only the types of the phone app are made from it")]
pub(crate) mod message;
mod pairing;
pub(crate) mod prs;
mod session;
mod stay;
pub(crate) mod todo;

pub(crate) use device::{DeviceId, DeviceName, MAX_DEVICES, counter_advances};
pub(crate) use event::Event;
pub(crate) use limits::{Tries, Try, Window};
pub(crate) use pairing::{Code, Pairing, Refused};
pub(crate) use session::{Deadline, STEP};
pub(crate) use stay::Stay;
pub(crate) mod steps;
