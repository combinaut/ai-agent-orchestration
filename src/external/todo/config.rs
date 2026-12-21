use crate::{
    domain::{settings::Values, todo::Error},
    external::settings,
    paths::Paths,
};
use std::path::PathBuf;

pub(crate) struct Config {
    pub(crate) coordinator: PathBuf,
    values: Values,
}

impl Config {
    pub(crate) fn load() -> Result<Self, Error> {
        let coordinator = Paths::from_env()
            .map_err(|_| Error::Config)?
            .claude
            .root()
            .join("coordinator");
        let values = settings::values().map_err(|_| Error::Config)?;
        Ok(Self {
            coordinator,
            values,
        })
    }

    pub(super) fn herdr(&self) -> String {
        std::env::var("HERDR_BIN_PATH")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.values
                    .get("ORCH_HERDR_BIN")
                    .filter(|s| !s.is_empty())
                    .cloned()
            })
            .unwrap_or_else(|| "herdr".into())
    }
    pub(crate) fn path(&self, key: &str, default: &str) -> PathBuf {
        self.values
            .get(key)
            .filter(|value| !value.is_empty())
            .map_or_else(|| self.coordinator.join(default), PathBuf::from)
    }
}
