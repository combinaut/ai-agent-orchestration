#[derive(Clone, Copy)]
pub(crate) enum MessageEvent {
    #[cfg(feature = "remote")]
    Sent,
    #[cfg(feature = "remote")]
    Woken,
    Read,
    NotSent,
}

impl MessageEvent {
    pub(crate) fn name(self) -> &'static str {
        match self {
            #[cfg(feature = "remote")]
            Self::Sent => "message sent",
            #[cfg(feature = "remote")]
            Self::Woken => "message woken",
            Self::Read => "message read",
            Self::NotSent => "message not sent",
        }
    }
}
