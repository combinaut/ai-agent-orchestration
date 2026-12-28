use std::fmt::{self, Display};

#[derive(Debug)]
pub(crate) enum GuardError {
    Denied(String),
    Pattern(&'static regex::Error),
}
impl GuardError {
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::Denied(_) | Self::Pattern(_) => super::DENIED,
        }
    }
}
impl Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied(reason) => f.write_str(reason),
            Self::Pattern(error) => write!(f, "Cannot compile guard pattern: {error}"),
        }
    }
}
impl std::error::Error for GuardError {}
