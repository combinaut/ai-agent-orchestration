use super::{Command, Path, fs, repo, settings};
#[test]
fn warnings() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    super::init(d);
    for global in [false, true] {
        check_warnings(d, global);
    }
}
fn check_warnings(d: &Path, global: bool) {
    let path = d.join(settings_name(global));
    let key = "ORCH_REVIEW_FINALIZE_COMMANDS";
    let old = "/finalize-code-comments";
    let new = "/finalize-sweep";
    for (file, export, warn) in [
        (old, None, true),
        (
            "/finalize-change-footprint|/finalize-code-comments",
            None,
            true,
        ),
        ("/finalize-sweep|/finalize-code-comments", None, false),
        (new, None, false),
        ("", None, false),
        (old, Some(new), false),
        (new, Some(old), true),
    ] {
        let out = warning_command(d, &path, global, file, export)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout)
                .contains(&format!("{key}={}\n", export.unwrap_or(file)))
        );
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err.lines().count(), usize::from(warn));
        if warn {
            check_source(&path, global, export.map(|_| key), &err);
        }
    }
}
fn check_source(path: &Path, global: bool, export: Option<&str>, err: &str) {
    let file = if global {
        path.to_owned()
    } else {
        path.canonicalize().unwrap()
    };
    let source = export.map_or_else(
        || file.display().to_string().replace('\n', "\\n"),
        str::to_string,
    );
    assert!(
        err.contains(&format!("{source} sets review.finalize_commands")),
        "{err:?}"
    );
}

fn warning_command(
    d: &Path,
    path: &Path,
    global: bool,
    file: &str,
    export: Option<&str>,
) -> Command {
    let key = "ORCH_REVIEW_FINALIZE_COMMANDS";
    let items: Vec<_> = file.split('|').filter(|s| !s.is_empty()).collect();
    fs::write(path, format!("review.finalize_commands={items:?}")).unwrap();
    let mut cmd = if global { settings(d) } else { repo(d) };
    if global {
        cmd.env("ORCH_CONFIG", path);
    }
    cmd.envs(export.map(|v| (key, v)));
    cmd
}

fn settings_name(global: bool) -> &'static str {
    if global {
        "odd\nname.toml"
    } else {
        ".orchestration.toml"
    }
}

#[test]
fn ignored_key_warns_once() {
    let home = tempfile::tempdir().unwrap();
    let cfg = home.path().join("settings.toml");
    fs::write(&cfg, "watchers.python3 = 'python3'\n").unwrap();
    let out = settings(home.path())
        .env("ORCH_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(err.lines().count(), 1, "{err:?}");
}
