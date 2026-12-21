use super::*;
use crate::domain::setup::{Action, plan};
use std::os::unix::fs::{PermissionsExt, symlink};

fn fixture(root: &Path) -> Facts {
    let mut f = Facts::default();
    f.layout.home = root.into();
    f.layout.orch = root.join(".orch");
    f.layout.repo = root.join("repo");
    f.layout.codex = root.join("custom");
    f.settings.path = root.join("config");
    fs::create_dir(f.layout.claude()).unwrap();
    fs::create_dir(&f.layout.codex).unwrap();
    f.instructions.snippet = "start\nnew\nend\n".into();
    f
}

#[test]
fn looping_rules_are_skipped() {
    let home = tempdir().unwrap();
    let mut f = fixture(home.path());
    let src = Source {
        root: home.path().into(),
        revision: "HEAD",
    };
    fs::create_dir(home.path().join("snippets")).unwrap();
    fs::write(
        home.path().join("snippets/CLAUDE.md.snippet"),
        "start\nend\n",
    )
    .unwrap();
    let files = [
        f.layout.claude().join("CLAUDE.md"),
        f.layout.codex.join("AGENTS.md"),
    ];
    for p in &files {
        symlink(p.file_name().unwrap(), p).unwrap();
    }
    f.instructions = files::rules(&f.layout, &src, &f.inventory).unwrap();
    f.entries = files::rule_entries(&f.layout).unwrap();
    let actions = plan(&f);
    for path in files {
        assert!(path.is_symlink());
        assert!(!actions.contains(&Action::Write(path)));
    }
    let notes = f.rule_notices();
    assert_eq!(notes.skipped.len(), 2);
    assert!(
        notes
            .skipped
            .iter()
            .all(|s| s.contains("cannot resolve symlink"))
    );
}

fn write(f: &Facts, actions: &[Action]) {
    let mut writer = apply::Writer::new(f, actions, "").unwrap();
    for action in actions {
        writer.execute(action).unwrap();
    }
}

#[test]
fn linked_documents_keep_modes_and_personal_content() {
    let home = tempdir().unwrap();
    let mut f = fixture(home.path());
    let claude = f.layout.claude();
    let files = [
        (claude.join("settings.json"), "{}", "bind-self"),
        (claude.join("CLAUDE.md"), "start\nold\nend\n", "new"),
        (
            f.layout.codex.join("AGENTS.md"),
            "mine",
            "mine\n<!-- orchestration-rules",
        ),
    ];
    for (path, text, _) in &files {
        let dest = home.path().join(path.file_name().unwrap());
        fs::write(&dest, text).unwrap();
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&dest, path).unwrap();
        f.entries.insert(
            path.clone(),
            Entry::Link {
                target: dest.clone(),
                resolved: Some(dest),
                content: Some((*text).into()),
            },
        );
    }
    let actions = plan(&f);
    write(&f, &actions);
    for (path, _, expected) in files {
        assert!(path.is_symlink());
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o640);
        assert!(read(&path).unwrap().contains(expected));
    }
}

#[test]
fn conflicting_edits_abort_without_partial_writes() {
    for (file, original) in [("settings.json", "{}"), ("CLAUDE.md", "start\nold\nend\n")] {
        let home = tempdir().unwrap();
        let mut f = fixture(home.path());
        let path = f.layout.claude().join(file);
        f.entries.insert(path.clone(), Entry::File(original.into()));
        fs::write(&path, original).unwrap();
        let actions = plan(&f);
        let mut writer = apply::Writer::new(&f, &actions, "").unwrap();
        let mut pair = actions
            .iter()
            .skip_while(|a| **a != Action::Backup(path.clone()));
        writer.execute(pair.next().unwrap()).unwrap();
        fs::write(&path, "concurrent edit").unwrap();
        assert!(writer.execute(pair.next().unwrap()).is_err());
        assert_eq!(read(&path).unwrap(), "concurrent edit");
        assert_eq!(fs::read_dir(f.layout.claude()).unwrap().count(), 1);
    }
}

#[test]
fn skill_backups_move_out_and_personal_names_stay() {
    let home = tempdir().unwrap();
    let mut f = fixture(home.path());
    f.inventory.skills.push("architect".into());
    let skills = f.layout.claude().join("skills");
    for name in [
        "architect",
        "architect.bak.20260101000000",
        "architect.bak.20260101000000.1",
        "mine.bak.notes",
        "mine.bak.20260101000000.notes",
    ] {
        let dir = skills.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), name).unwrap();
    }
    f.entries = files::links(&f.layout, &f.inventory, None).unwrap();
    write(&f, &plan(&f));
    assert!(skills.join("architect").is_symlink());
    assert_eq!(fs::read_dir(&skills).unwrap().count(), 3);
    assert!(skills.join("mine.bak.notes").is_dir());
    assert!(skills.join("mine.bak.20260101000000.notes").is_dir());
    check_backups(&f);
}
fn check_backups(f: &Facts) {
    let backups = f.layout.orch.join("setup/backups");
    let dir = fs::read_dir(backups)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("skills");
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        assert_eq!(
            read(&path.join("SKILL.md")).unwrap(),
            path.file_name().unwrap().to_str().unwrap()
        );
    }
    assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
}
