use std::path::{Path, PathBuf};
use std::time::Duration;

use super::SlotError;

/// Setting values as text: from the settings file or from exported variables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Values {
    pub(crate) max: Option<String>,
    pub(crate) dir: Option<String>,
    pub(crate) kill_grace: Option<String>,
    pub(crate) long_run: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) dir: PathBuf,
    pub(crate) max: usize,
    pub(crate) kill_grace: Duration,
    pub(crate) long_run: Option<Duration>,
}

impl Settings {
    pub(crate) fn resolve(
        exported: Values,
        file: Values,
        default_dir: &Path,
    ) -> Result<Self, SlotError> {
        let pick = |exported: Option<String>, file: Option<String>| {
            exported.or(file).filter(|value| !value.is_empty())
        };
        let source = if exported.max.is_some() {
            "ORCH_HEAVY_SLOTS_MAX"
        } else {
            "heavy_slots.max in settings.toml"
        };
        let max = pick(exported.max, file.max).map_or(Some(4), |text| whole_number(&text));
        let grace = pick(exported.kill_grace, file.kill_grace);
        let long_run = pick(exported.long_run, file.long_run);
        Ok(Self {
            dir: pick(exported.dir, file.dir).map_or_else(|| default_dir.to_owned(), PathBuf::from),
            max: max
                .filter(|max| *max > 0)
                .and_then(|max| usize::try_from(max).ok())
                .ok_or(SlotError::InvalidSetting(source, "positive"))?,
            kill_grace: seconds(grace, 10, "ORCH_HEAVY_SLOTS_KILL_GRACE")?,
            long_run: Some(seconds(long_run, 1800, "ORCH_HEAVY_SLOTS_LONG_RUN")?)
                .filter(|limit| !limit.is_zero()),
        })
    }
}

fn seconds(text: Option<String>, default: u32, name: &'static str) -> Result<Duration, SlotError> {
    text.map_or(Some(default), |text| whole_number(&text))
        .map(|seconds| Duration::from_secs(seconds.into()))
        .ok_or(SlotError::InvalidSetting(name, "non-negative"))
}

/// Reads decimal digits only: no sign, no spaces.
pub(crate) fn whole_number(text: &str) -> Option<u32> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(exported: Values, file: Values) -> Result<Settings, SlotError> {
        Settings::resolve(exported, file, Path::new("/home/me/.orch/state/slots"))
    }

    fn max(text: &str) -> Values {
        Values {
            max: Some(text.into()),
            ..Values::default()
        }
    }

    #[test]
    fn defaults_apply_without_values() {
        assert_eq!(
            resolve(Values::default(), Values::default()),
            Ok(Settings {
                dir: "/home/me/.orch/state/slots".into(),
                max: 4,
                kill_grace: Duration::from_secs(10),
                long_run: Some(Duration::from_mins(30)),
            })
        );
    }

    #[test]
    fn exported_value_wins_over_file_and_empty_means_default() {
        for (exported, file, expected) in [
            (Values::default(), max("8"), 8),
            (max("2"), max("8"), 2),
            (max(""), max("8"), 4),
            (max("08"), Values::default(), 8),
        ] {
            assert_eq!(resolve(exported, file).unwrap().max, expected);
        }
    }

    #[test]
    fn cap_must_be_positive() {
        for text in ["0", "-1", "+1", "four", "1.5", " 1"] {
            let file = resolve(Values::default(), max(text)).unwrap_err();
            assert_eq!(
                file.to_string(),
                "heavy-slot: heavy_slots.max in settings.toml must be a positive integer"
            );
            let error = resolve(max(text), Values::default()).unwrap_err();
            assert_eq!(error.exit_code(), 64);
            assert_eq!(
                error.to_string(),
                "heavy-slot: ORCH_HEAVY_SLOTS_MAX must be a positive integer"
            );
        }
    }

    #[test]
    fn times_are_decimal_seconds() {
        let values = |text: &str| Values {
            kill_grace: Some(text.into()),
            long_run: Some(text.into()),
            ..Values::default()
        };
        let settings = resolve(values("08"), Values::default()).unwrap();
        assert_eq!(settings.kill_grace, Duration::from_secs(8));
        assert_eq!(settings.long_run, Some(Duration::from_secs(8)));
        let off = resolve(values("0"), Values::default()).unwrap();
        assert_eq!((off.kill_grace, off.long_run), (Duration::ZERO, None));
        assert_eq!(
            resolve(values("soon"), Values::default())
                .unwrap_err()
                .exit_code(),
            64
        );
    }
}
