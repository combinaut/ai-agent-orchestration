use super::super::{Error, env, variable};
use super::{
    super::{Path, PathBuf, child},
    tools::{Version, executable},
};
pub(super) fn compatible(path: &Path) -> Result<bool, Error> {
    let result = child::run(path, |c| c.arg("--version"))?;
    Ok(result.status.success()
        && String::from_utf8_lossy(&result.stdout)
            .parse::<Version>()
            .is_ok_and(|v| v >= Version(3, 11, 0)))
}

pub(in crate::external::setup) fn interpreter(preferred: Option<&str>) -> Result<PathBuf, Error> {
    let fallbacks = env::var("ORCH_PYTHON_FALLBACKS")
        .unwrap_or_else(|_| "/opt/homebrew/bin/python3 /usr/local/bin/python3".into());
    let python = variable("ORCH_PYTHON3");
    let candidates = preferred
        .into_iter()
        .chain(python.iter().map(String::as_str))
        .chain(["python3"])
        .chain(fallbacks.split_whitespace())
        .chain(["python3.14", "python3.13", "python3.12", "python3.11"]);
    for candidate in candidates {
        if let Some(path) = executable(candidate)
            && compatible(&path)?
        {
            return Ok(path);
        }
    }
    Err(Error::Refused("Python 3.11 or newer not found".into()))
}

pub(in crate::external::setup) fn preflight() -> Result<(), Error> {
    let system = if cfg!(target_os = "macos") {
        System::Mac
    } else {
        System::Linux
    };
    require("jq", &system)?;
    interpreter(None).map(drop)
}

use crate::domain::setup::System;
pub(super) fn require(name: &str, system: &System) -> Result<PathBuf, Error> {
    executable(name).ok_or_else(|| missing(name, system))
}

fn missing(name: &str, system: &System) -> Error {
    let install = match system {
        System::Linux => "sudo apt-get install",
        System::Mac => "brew install",
    };
    Error::Refused(format!("{name} not found. Run {install} {name}"))
}

#[test]
fn dependency_fixes() {
    for name in ["jq", "curl", "python3"] {
        assert!(
            missing(name, &System::Mac)
                .to_string()
                .ends_with(&format!("brew install {name}"))
        );
        assert!(
            missing(name, &System::Linux)
                .to_string()
                .ends_with(&format!("sudo apt-get install {name}"))
        );
    }
}
