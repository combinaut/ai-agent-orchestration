use super::DeviceName;
use std::time::Duration;
use subtle::ConstantTimeEq;

const ALPHABET: &[u8; 31] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
const CODE_LENGTH: usize = 8;

/// Eight symbols of an alphabet without look-alikes.
#[derive(Clone)]
pub(crate) struct Code(String);

impl Code {
    /// Skips the bytes that would favour some symbols. Too few bytes give no code.
    pub(crate) fn from_random(bytes: &[u8]) -> Option<Self> {
        let fair = bytes.iter().filter(|byte| **byte < 248);
        let code: String = fair
            .map(|byte| char::from(ALPHABET[usize::from(byte % 31)]))
            .take(CODE_LENGTH)
            .collect();
        (code.len() == CODE_LENGTH).then_some(Self(code))
    }

    fn matches(&self, input: &str) -> bool {
        let typed: String = input
            .chars()
            .filter(|c| !matches!(c, ' ' | '-'))
            .map(|c| c.to_ascii_uppercase())
            .collect();
        self.0.as_bytes().ct_eq(typed.as_bytes()).into()
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (first, second) = self.0.split_at(CODE_LENGTH / 2);
        write!(f, "{first}-{second}")
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Refused {
    /// A try at an open code.
    Wrong,
    Closed,
}

pub(crate) struct Pairing {
    open: Option<(Code, DeviceName)>,
    expires: Duration,
    attempts: u8,
    reset: Duration,
}

impl Pairing {
    pub(crate) fn new(open: Option<(Code, DeviceName)>, now: Duration) -> Self {
        Self {
            reset: if open.is_some() {
                now + Duration::from_secs(300)
            } else {
                Duration::ZERO
            },
            open,
            expires: now + Duration::from_secs(300),
            attempts: 5,
        }
    }

    pub(crate) fn replace(&mut self, open: (Code, DeviceName), now: Duration) -> bool {
        if now >= self.reset {
            *self = Self::new(Some(open), now);
            return true;
        }
        if self.attempts == 0 {
            return false;
        }
        self.expires = now + Duration::from_secs(300);
        self.open = Some(open);
        true
    }

    pub(crate) fn remaining(&self, now: Duration) -> u64 {
        if self.open.is_none() || self.attempts == 0 {
            return 0;
        }
        let left = self.expires.saturating_sub(now);
        left.as_secs() + u64::from(left.subsec_nanos() != 0)
    }

    pub(crate) fn expired(&self, now: Duration) -> bool {
        self.open.is_some() && now >= self.expires
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    /// Returns the name of the device that the code was made for.
    pub(crate) fn redeem(&mut self, input: &str, now: Duration) -> Result<DeviceName, Refused> {
        if now >= self.expires || self.attempts == 0 || self.open.is_none() {
            return Err(Refused::Closed);
        }
        if now >= self.reset {
            self.reset = now + Duration::from_secs(300);
            self.attempts = 5;
        }
        self.attempts -= 1;
        self.open
            .take_if(|(code, _)| code.matches(input))
            .map(|(_, name)| name)
            .ok_or(Refused::Wrong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: &str = "2222-2222";
    const WRONG: &str = "2222-2223";

    fn pairing(now: Duration) -> Pairing {
        let code = Code::from_random(&[0; 8]).unwrap();
        Pairing::new(Some((code, "iPhone".parse().unwrap())), now)
    }

    #[test]
    fn redeem_refills_five_tries_at_the_window_boundary() {
        let mut p = pairing(Duration::ZERO);
        let end = Duration::from_secs(300);
        let before = Duration::from_secs(299);
        assert!(p.replace(pairing(before).open.unwrap(), before));
        assert_eq!(p.redeem(WRONG, before).unwrap_err(), Refused::Wrong);
        for _ in 0..5 {
            assert_eq!(p.redeem(WRONG, end).unwrap_err(), Refused::Wrong);
        }
        assert_eq!(p.redeem(RIGHT, end).unwrap_err(), Refused::Closed);
    }

    #[test]
    fn typed_spelling_is_free() {
        let now = Duration::from_secs(1000);
        let code = Code::from_random(&[8, 9, 10, 11, 12, 13, 14, 15]).unwrap();
        assert_eq!(code.to_string(), "ABCD-EFGH");
        for typed in ["ABCD-EFGH", "abcdefgh", " abcd efgh "] {
            let open = Some((code.clone(), "iPhone".parse().unwrap()));
            let name = Pairing::new(open, now).redeem(typed, now).unwrap();
            assert_eq!(name.as_str(), "iPhone");
        }
    }

    #[test]
    fn code_uses_only_fair_bytes() {
        let bytes: Vec<u8> = (240..=255).collect();
        let code = Code::from_random(&bytes).unwrap();
        assert_eq!(code.to_string(), "STUV-WXYZ");
        assert!(Code::from_random(&bytes[1..]).is_none());
    }

    #[test]
    fn code_is_single_use() {
        let now = Duration::from_secs(1000);
        let mut pairing = pairing(now);
        assert!(pairing.redeem(RIGHT, now).is_ok());
        assert!(pairing.redeem(RIGHT, now).is_err());
    }

    #[test]
    fn final_fraction_is_still_valid() {
        assert_eq!(
            pairing(Duration::ZERO).remaining(Duration::from_millis(299_999)),
            1
        );
    }
    #[test]
    fn expired_code_fails() {
        let now = Duration::from_secs(1000);
        let late = now + Duration::from_secs(300);
        assert!(pairing(now).redeem(RIGHT, late).is_err());
    }

    #[test]
    fn five_failures_lock_pairing() {
        let now = Duration::from_secs(1000);
        let mut pairing = pairing(now);
        for n in 0..10 {
            let expected = if n < 5 {
                Refused::Wrong
            } else {
                Refused::Closed
            };
            assert_eq!(pairing.redeem(WRONG, now).unwrap_err(), expected);
        }
        assert!(pairing.redeem(RIGHT, now).is_err());
    }
}
