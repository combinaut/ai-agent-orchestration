use super::DeviceId;

/// What the log can hold. No variant carries free text.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Watch(DeviceId, u64, u64, super::chat::Action),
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
            Self::Watch(_, _, _, action) => match action {
                super::chat::Action::Open => "watch",
                super::chat::Action::End => "watch ended",
                super::chat::Action::Handover => "watch handover",
                super::chat::Action::Denied => "watch denied",
            },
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
            Self::Watch(id, ..) => Some(id),
            Self::Paired(id) | Self::SignedIn(id) | Self::SignedOut(id) | Self::LockedOut(id) => {
                Some(id)
            }
            Self::SignInFailed(id) | Self::SignInPaused(id) => id,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MessageEvent {
    Sent,
    Woken,
    Read,
    NotSent,
}

impl MessageEvent {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sent => "message sent",
            Self::Woken => "message woken",
            Self::Read => "message read",
            Self::NotSent => "message not sent",
        }
    }
}
