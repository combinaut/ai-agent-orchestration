use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(crate) const MAX_DEVICES: usize = 8;
const MAX_NAME: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct DeviceId(Uuid);

impl DeviceId {
    pub(crate) fn from_random(bytes: [u8; 16]) -> Self {
        Self(uuid::Builder::from_random_bytes(bytes).into_uuid())
    }

    pub(crate) fn uuid(self) -> Uuid {
        self.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct DeviceName(String);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("a device name has 1 to 32 letters, digits, spaces or plain signs")]
pub(crate) struct InvalidName;

impl DeviceName {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

fn printable(c: char) -> bool {
    c.is_alphanumeric() || c.is_ascii_graphic() || matches!(c, ' ' | '’')
}

impl TryFrom<String> for DeviceName {
    type Error = InvalidName;

    fn try_from(name: String) -> Result<Self, InvalidName> {
        let valid = (1..=MAX_NAME).contains(&name.chars().count())
            && name.trim() == name
            && name.chars().all(printable);
        valid.then_some(Self(name)).ok_or(InvalidName)
    }
}

impl std::str::FromStr for DeviceName {
    type Err = InvalidName;

    fn from_str(name: &str) -> Result<Self, InvalidName> {
        name.to_owned().try_into()
    }
}

impl From<DeviceName> for String {
    fn from(name: DeviceName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_printable() {
        let longest = "é".repeat(32);
        let too_long = "é".repeat(33);
        for (name, valid) in [
            ("iPhone", true),
            ("Zoë’s iPhone 2", true),
            (&longest, true),
            (&too_long, false),
            ("", false),
            (" iPhone", false),
            ("a\nb", false),
            ("a\u{1b}[2Jb", false),
            ("a\u{202e}b", false),
        ] {
            assert_eq!(name.parse::<DeviceName>().is_ok(), valid, "{name:?}");
        }
    }
}
