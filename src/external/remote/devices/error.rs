use crate::{domain::remote::MAX_DEVICES, external::remote::log};
use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("cannot read {0}: {1}. Nobody can sign in. Move the file away and pair again")]
    Damaged(PathBuf, String),
    #[error("the server is already running. Switch it off with: orch remote off")]
    Running,
    #[error("another change of the device file is running")]
    Busy,
    #[error("{MAX_DEVICES} devices are paired already")]
    Full,
    #[error("a device with this name or passkey is paired already")]
    Duplicate,
    #[error("the device is no longer paired or its counter went back")]
    Rejected,
    #[error("no paired device has this name")]
    Unknown,
    #[error("the device file would be too large")]
    TooLarge,
    #[error(transparent)]
    Log(#[from] log::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}
