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
    if executable("jq").is_none() {
        return Err(Error::Refused("jq not found".into()));
    }
    interpreter(None).map(drop)
}
