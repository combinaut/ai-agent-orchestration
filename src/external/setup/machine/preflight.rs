use super::super::{Error, env, variable};
use super::tools::{executable, succeeds};

fn python_available() -> Result<bool, Error> {
    let fallbacks = env::var("ORCH_PYTHON_FALLBACKS")
        .unwrap_or_else(|_| "/opt/homebrew/bin/python3 /usr/local/bin/python3".into());
    let python = variable("ORCH_PYTHON3");
    let candidates = python
        .iter()
        .map(String::as_str)
        .chain(["python3"])
        .chain(fallbacks.split_whitespace())
        .chain(["python3.14", "python3.13", "python3.12", "python3.11"]);
    let args = [
        "-I",
        "-B",
        "-S",
        "-c",
        "import sys;sys.exit(sys.version_info < (3,11))",
    ];
    for candidate in candidates {
        if let Some(path) = executable(candidate)
            && succeeds(path, &args)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in crate::external::setup) fn preflight() -> Result<(), Error> {
    if executable("jq").is_none() {
        return Err(Error::Refused("jq not found".into()));
    }
    if !python_available()? {
        return Err(Error::Refused("Python 3.11 or newer not found".into()));
    }
    Ok(())
}
