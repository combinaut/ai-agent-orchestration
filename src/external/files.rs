use crate::domain::reviews::{Error, Result};
use std::path::Path;

pub(crate) fn record(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Error::NoRecord,
        _ => Error::Io(error),
    })
}
