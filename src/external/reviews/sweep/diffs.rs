use super::{Outcome, Slice, fail, raw};
use std::{env, fs};
pub(super) fn write(slices: &[Slice], base: &str, head: &str) -> Outcome<tempfile::TempDir> {
    let dir = temp()?;
    let args = [
        "--literal-pathspecs",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "-M",
        base,
        head,
        "--",
    ];
    fs::write(dir.path().join("pr.diff"), raw(&args)?).map_err(fail)?;
    for (index, slice) in slices.iter().enumerate() {
        let paths = slice
            .files
            .iter()
            .flat_map(|c| [Some(c.path.as_str()), c.old.as_deref()])
            .flatten();
        let names = args.into_iter().chain(paths).collect::<Vec<_>>();
        fs::write(
            dir.path().join(format!("slice-{}.diff", index + 1)),
            raw(&names)?,
        )
        .map_err(fail)?;
    }
    Ok(dir)
}
fn temp() -> Outcome<tempfile::TempDir> {
    let dir = tempfile::Builder::new()
        .prefix("orch-sweep-diffs-")
        .tempdir()
        .map_err(fail)?;
    if dir
        .path()
        .canonicalize()
        .map_err(fail)?
        .starts_with(env::current_dir().map_err(fail)?)
    {
        return Err(fail(
            "the diff folder is inside the checkout; set TMPDIR outside it",
        ));
    }
    Ok(dir)
}
pub(super) fn big() -> Outcome<bool> {
    let mut big = false;
    for name in [".orchestration.toml", ".orchestration.local.toml"] {
        if !std::path::Path::new(name).exists() {
            continue;
        }
        let text = fs::read_to_string(name).map_err(fail)?;
        let settings = toml::de::DeTable::parse(&text).map_err(fail)?;
        if let Some(value) = settings
            .get_ref()
            .get("guard")
            .and_then(|v| v.get_ref().as_table())
            .and_then(|v| v.get("big_repo"))
            .and_then(|v| v.get_ref().as_bool())
        {
            big = value;
        }
    }
    Ok(big)
}
