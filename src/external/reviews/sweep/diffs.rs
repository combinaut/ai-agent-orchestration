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
    let common = super::git_text(&["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .map_err(fail)?;
    let main = std::path::Path::new(common.trim_end())
        .parent()
        .ok_or_else(|| fail("missing Git common directory"))?;
    settings(&env::current_dir().map_err(fail)?, main)
}
fn settings(root: &std::path::Path, main: &std::path::Path) -> Outcome<bool> {
    let local = ".orchestration.local.toml";
    let mut big = false;
    let personal = if root.join(local).exists() {
        root
    } else {
        main
    };
    for path in [root.join(".orchestration.toml"), personal.join(local)] {
        if !path.try_exists().map_err(fail)? {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(fail)?;
        let values = crate::domain::settings::committed(&path.display().to_string(), &text)
            .map_err(|e| fail(format!("settings: {e}")))?;
        if let Some(value) = values.get("ORCH_BIG_REPO") {
            big = value == "1";
        }
    }
    Ok(big)
}

#[test]
fn detached_settings_validate_and_inherit_personal_rules() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path();
    let root = main.join("detached");
    fs::create_dir(&root).unwrap();
    assert!(!settings(&root, main).unwrap());
    fs::write(
        main.join(".orchestration.local.toml"),
        "guard.big_repo=true",
    )
    .unwrap();
    assert!(settings(&root, main).unwrap());
    fs::write(root.join(".orchestration.toml"), r#"guard.big_repo="yes""#).unwrap();
    assert!(
        settings(&root, main)
            .unwrap_err()
            .1
            .contains("guard.big_repo")
    );
}
