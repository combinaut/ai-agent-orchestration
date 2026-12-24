use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

type Paths = BTreeSet<(PathBuf, Option<PathBuf>)>;

pub(super) fn matches(root: &Path, plan: &str) {
    let mut expected = Paths::new();
    let personal = root
        .canonicalize()
        .unwrap()
        .join(".claude/statusline-command.sh");
    assert_eq!(fs::read_to_string(&personal).unwrap(), "original");
    expected.insert((personal, None));
    for line in plan.lines() {
        let mut fields = line.split('\t');
        let action = fields.next().unwrap();
        let path = Path::new(fields.next().unwrap());
        match action {
            "write" | "merge" | "link" => {
                let parent = path.parent().unwrap().canonicalize().unwrap();
                let target = (action == "link").then(|| PathBuf::from(fields.next().unwrap()));
                expected.insert((parent.join(path.file_name().unwrap()), target));
            }
            "backup" => {
                let dir = root
                    .canonicalize()
                    .unwrap()
                    .join(".orch/setup/backups/DATE");
                expected.insert((dir.join(path.file_name().unwrap()), None));
            }
            "register" if cfg!(target_os = "linux") => systemd_link(&mut expected, root, path),
            "activate" => aliases(root, &mut expected),
            _ => (),
        }
    }
    let actual = installed(root);
    let differences: Vec<_> = actual.symmetric_difference(&expected).collect();
    assert!(differences.is_empty(), "{differences:#?}");
}

fn systemd_link(expected: &mut Paths, root: &Path, path: &Path) {
    let unit = root
        .canonicalize()
        .unwrap()
        .join(".config/systemd/user")
        .join(path.file_name().unwrap());
    expected.insert((unit, Some(path.into())));
}

fn aliases(root: &Path, expected: &mut Paths) {
    let journal = root.join(".orch/setup/journal");
    for entry in walkdir::WalkDir::new(&journal) {
        let entry = entry.unwrap();
        let rel = entry.path().strip_prefix(&journal).unwrap();
        if !entry.file_type().is_file()
            || rel.starts_with("managed")
            || matches!(
                rel.to_str(),
                Some("checks" | "existing" | "complete" | "services")
            )
        {
            continue;
        }
        let record: serde_json::Value =
            serde_json::from_slice(&fs::read(entry.path()).unwrap()).unwrap();
        let link = root.join(".claude").join(rel);
        assert_eq!(record["from"], link.to_str().unwrap());
        let target = PathBuf::from(record["to"].as_str().unwrap());
        expected.insert((
            root.canonicalize().unwrap().join(".claude").join(rel),
            Some(target),
        ));
    }
}

fn installed(root: &Path) -> Paths {
    let home = root.canonicalize().unwrap();
    let release = Path::new(".orch/releases").join(env!("CARGO_PKG_VERSION"));
    let stamp = regex::Regex::new("^\\.orch/setup/backups/[0-9-]+/").unwrap();
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let rel = e.path().strip_prefix(root).unwrap();
            rel != Path::new(".orch/setup/install.json")
                && rel != Path::new("bin")
                && rel != release
                && rel != Path::new(".orch/setup/journal")
        })
        .map(Result::unwrap)
        .filter(|e| !e.file_type().is_dir())
        .map(|e| {
            let rel = e.path().strip_prefix(root).unwrap().to_str().unwrap();
            let path = home.join(stamp.replace(rel, ".orch/setup/backups/DATE/").as_ref());
            let target = e
                .file_type()
                .is_symlink()
                .then(|| fs::read_link(e.path()).unwrap());
            (path, target)
        })
        .collect()
}
