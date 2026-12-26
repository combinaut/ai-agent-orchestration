use crate::{
    domain::{settings::Values, todo::Error},
    external::settings,
    paths::Paths,
};
use std::path::PathBuf;

pub(crate) struct Config {
    pub(crate) coordinator: PathBuf,
    pub(crate) paths: Paths,
    values: Values,
}

impl Config {
    pub(crate) fn load() -> Result<Self, Error> {
        let paths = Paths::from_env().map_err(|e| Error::Config(e.to_string()))?;
        let coordinator = paths.claude.root().join("coordinator");
        let values = settings::values().map_err(|e| Error::Config(e.to_string()))?;
        Ok(Self {
            coordinator,
            paths,
            values,
        })
    }

    pub(crate) fn herdr(&self) -> String {
        crate::external::agents::herdr_binary(|| self.values.get("ORCH_HERDR_BIN").cloned())
    }
    pub(crate) fn status_dir(&self) -> PathBuf {
        crate::external::status_file::directory(
            self.paths.claude.root(),
            &self.values["ORCH_USER_TODO_STATUS_DIR"],
        )
    }
    pub(crate) fn path(&self, key: &str, default: &str) -> PathBuf {
        self.values
            .get(key)
            .filter(|value| !value.is_empty())
            .map_or_else(|| self.coordinator.join(default), PathBuf::from)
    }
}
