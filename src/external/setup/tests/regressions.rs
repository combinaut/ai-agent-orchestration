use super::*;

#[test]
fn fetch_names_rejected_tags() {
    let repo = Repo::new();
    git(repo.path(), &["tag", "trial"]).unwrap();
    let clone = tempdir().unwrap();
    git(clone.path(), &["clone", repo.path().to_str().unwrap(), "."]).unwrap();
    git(
        clone.path(),
        &[
            "config",
            "--add",
            "remote.origin.fetch",
            "refs/tags/*:refs/tags/*",
        ],
    )
    .unwrap();
    repo.commit("next");
    git(repo.path(), &["tag", "-f", "trial"]).unwrap();
    let error = super::checkout::fetch(clone.path(), repo.path().to_str().unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("git fetch") && error.contains("trial"),
        "{error}"
    );
}

#[test]
fn backup_uses_local_clock() {
    let now = || {
        jiff::ZonedDateTime::now()
            .strftime("%Y%m%d-%H%M%S")
            .to_string()
    };
    let before = now();
    let path = backup_path(&Layout::default());
    let after = now();
    let name = path.file_name().unwrap().to_string_lossy();
    assert!(
        name.starts_with(&before) || name.starts_with(&after),
        "{path:?}"
    );
}
