use super::super::{Error, PathBuf};
use super::tools::executable;
pub(in crate::external::setup) fn preflight() -> Result<(), Error> {
    let system = if cfg!(target_os = "macos") {
        System::Mac
    } else {
        System::Linux
    };
    require("jq", &system).map(drop)
}

use crate::domain::setup::System;
pub(in crate::external::setup) fn require(name: &str, system: &System) -> Result<PathBuf, Error> {
    executable(name).ok_or_else(|| missing(name, system))
}

fn missing(name: &str, system: &System) -> Error {
    let install = match system {
        System::Linux => "sudo apt-get install",
        System::Mac => "brew install",
    };
    if name == "git" && *system == System::Mac {
        return Error::Refused(
            "git not found. Run xcode-select --install or brew install git".into(),
        );
    }
    Error::Refused(format!("{name} not found. Run {install} {name}"))
}

#[test]
fn dependency_fixes() {
    for name in ["jq", "curl"] {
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
