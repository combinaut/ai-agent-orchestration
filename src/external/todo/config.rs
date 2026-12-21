use crate::{domain::todo::Error, paths::Paths};
use std::{collections::BTreeMap, path::PathBuf, process::Command};

pub(crate) struct Config {
    pub(crate) coordinator: PathBuf,
    values: BTreeMap<String, String>,
}

impl Config {
    pub(super) fn program(&self, key: &str, default: &str) -> std::ffi::OsString {
        self.values
            .get(key)
            .map_or_else(|| default.into(), Into::into)
    }
    pub(crate) fn load() -> Result<Self, Error> {
        let coordinator = Paths::from_env()
            .map_err(|_| Error::Config)?
            .claude
            .root()
            .join("coordinator");
        let result = Command::new("/bin/bash")
            .args([
                "-c",
                r#"source "$1" && orch_load_config && orch_export_config && env -0"#,
                "todo",
            ])
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/coordinator/watchers/coord-lib.sh"
            ))
            .output()
            .map_err(|_| Error::Config)?;
        if !result.status.success() {
            return Err(Error::Config);
        }
        let values = String::from_utf8_lossy(&result.stdout)
            .split('\0')
            .filter(|s| s.starts_with("ORCH_"))
            .filter_map(|s| s.split_once('='))
            .filter(|(_, value)| !value.is_empty())
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        Ok(Self {
            coordinator,
            values,
        })
    }

    pub(crate) fn path(&self, key: &str, default: &str) -> PathBuf {
        self.values
            .get(key)
            .map_or_else(|| self.coordinator.join(default), PathBuf::from)
    }
}
