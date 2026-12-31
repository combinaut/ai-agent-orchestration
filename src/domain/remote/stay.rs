use crate::domain::settings::Values;
use std::time::Duration;

const SETTING: &str = "ORCH_REMOTE_STAY_SIGNED_IN";
const DAY: u64 = 24;

/// How long a signed-in session lasts without use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stay {
    /// The value in the settings, which is also what the phone shows.
    pub(crate) name: &'static str,
    pub(crate) limit: Duration,
}

const fn stay(name: &'static str, limit: Duration) -> Stay {
    Stay { name, limit }
}

const CHOICES: [Stay; 5] = [
    stay("5 minutes", Duration::from_mins(5)),
    stay("1 hour", Duration::from_hours(1)),
    stay("12 hours", Duration::from_hours(12)),
    stay("7 days", Duration::from_hours(7 * DAY)),
    stay("30 days", Duration::from_hours(30 * DAY)),
];

/// The shortest time.
impl Default for Stay {
    fn default() -> Self {
        CHOICES[0]
    }
}

impl Stay {
    pub(crate) fn of(values: &Values) -> Option<Self> {
        let name = values.get(SETTING)?;
        CHOICES.into_iter().find(|stay| stay.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::{STAYS, settings};

    fn of(value: &str) -> Option<Stay> {
        Stay::of(&Values::from([(SETTING, value.into())]))
    }

    #[test]
    fn every_choice_of_the_setting_has_its_time() {
        let hours = STAYS.iter().map(|name| of(name).unwrap().limit.as_secs());
        let expected = [300, 3600, 12 * 3600, 7 * 86400, 30 * 86400];
        assert_eq!(hours.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn the_default_is_30_days() {
        let setting = settings().find(|one| one.env == SETTING).unwrap();
        assert_eq!(of(setting.default).unwrap().limit.as_secs(), 30 * 86400);
    }

    #[test]
    fn an_unknown_value_is_no_time() {
        for value in ["", "0", "for ever", "31 days"] {
            assert_eq!(of(value), None, "{value}");
        }
        assert_eq!(Stay::of(&Values::new()), None);
    }
}
