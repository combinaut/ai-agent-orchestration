use super::DeviceId;

/// What the log can hold. No variant carries free text.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Started,
    Stopped,
    CodeMade,
    Paired(DeviceId),
    PairingFailed,
    SignedIn(DeviceId),
    SignInFailed(Option<DeviceId>),
    SignInPaused(Option<DeviceId>),
    SignedOut(DeviceId),
    LockedOut(DeviceId),
}

impl Event {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Stopped => "stopped",
            Self::CodeMade => "code made",
            Self::Paired(_) => "paired",
            Self::PairingFailed => "pairing failed",
            Self::SignedIn(_) => "signed in",
            Self::SignInFailed(_) => "sign-in failed",
            Self::SignInPaused(_) => "sign-in paused",
            Self::SignedOut(_) => "signed out",
            Self::LockedOut(_) => "locked out",
        }
    }

    pub(crate) fn device(self) -> Option<DeviceId> {
        match self {
            Self::Started | Self::Stopped | Self::CodeMade | Self::PairingFailed => None,
            Self::Paired(id) | Self::SignedIn(id) | Self::SignedOut(id) | Self::LockedOut(id) => {
                Some(id)
            }
            Self::SignInFailed(id) | Self::SignInPaused(id) => id,
        }
    }
}
