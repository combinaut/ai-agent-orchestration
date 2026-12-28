use super::*;

#[test]
fn foreign_shared_skill_survives() {
    let mut f = fixture();
    f.inventory.skills.push("demo".into());
    let path = f.layout.home.join(".agents/skills/demo");
    for entry in [Entry::Directory, link("/foreign")] {
        f.entries.insert(path.clone(), entry);
        assert!(!plan(&f).contains(&Action::Backup(path.clone())));
    }
    f.entries.insert(path.clone(), link("/kit/obsolete"));
    let actions = plan(&f);
    assert!(actions.windows(2).any(|pair| pair
        == [
            Action::Backup(path.clone()),
            Action::Link(path.clone(), "/kit/skills/demo".into())
        ]));
}

#[test]
fn only_owned_stale_links_are_removed() {
    let mut f = fixture();
    let old = f.layout.claude().join("coordinator/test.py");
    let other = f.layout.claude().join("coordinator/mine");
    f.manifest = Some(BTreeSet::from([old.clone(), other.clone()]));
    f.entries
        .insert(old.clone(), link("/kit/coordinator/test.py"));
    f.entries.insert(other.clone(), link("/other/test.py"));
    let actions = plan(&f);
    assert!(actions.contains(&Action::Remove(old)));
    assert!(!actions.contains(&Action::Remove(other)));
}

#[test]
fn coordinator_parent_is_replaced_once() {
    let mut f = fixture();
    let dir = f.layout.claude().join("coordinator");
    f.entries.insert(dir.clone(), link("/kit/coordinator"));
    f.inventory
        .sources
        .push((Destination::Claude, "coordinator/item".into()));
    let actions = plan(&f);
    assert_eq!(
        actions
            .iter()
            .filter(|a| a == &&Action::Backup(dir.clone()))
            .count(),
        1
    );
    assert!(actions.contains(&Action::Directory(dir)));
}

#[test]
fn upstream_skill_deletion_removes_all_three_links() {
    let mut f = fixture();
    f.checkout = Checkout::Behind;
    let paths = [
        f.layout.claude(),
        f.layout.plugin(),
        f.layout.home.join(".agents"),
    ]
    .map(|p| p.join("skills/gone"));
    f.manifest = Some(paths.clone().into());
    for path in &paths {
        f.entries.insert(path.clone(), link("/kit/skills/gone"));
    }
    let actions = plan(&f);
    for path in paths {
        assert!(actions.contains(&Action::Remove(path)));
    }
}

#[test]
fn linked_skills_keeps_personal_backups() {
    let mut f = fixture();
    let skills = f.layout.claude().join("skills");
    let backup = skills.join("old.bak.20250101010101");
    f.entries.insert(skills, link("/dot/skills"));
    f.entries.insert(backup.clone(), Entry::Directory);
    assert!(!plan(&f).contains(&Action::Backup(backup)));
}

#[test]
fn dangling_foreign_link_survives() {
    let mut f = fixture();
    let path = f.layout.claude().join("obsolete");
    f.manifest = Some([path.clone()].into());
    f.entries.insert(
        path.clone(),
        Entry::Link {
            target: "/foreign".into(),
            resolved: None,
            content: None,
        },
    );
    assert!(!plan(&f).contains(&Action::Remove(path)));
}

#[test]
fn existing_unlisted_source_survives() {
    let mut f = fixture();
    let path = f.layout.claude().join("obsolete");
    f.manifest = Some([path.clone()].into());
    f.entries.insert(path.clone(), link("/kit/existing"));
    assert!(!plan(&f).contains(&Action::Remove(path)));
}

#[test]
fn user_linked_parent_survives() {
    let mut f = fixture();
    f.inventory
        .sources
        .push((Destination::Claude, "hooks/test".into()));
    let parent = f.layout.claude().join("hooks");
    f.entries.insert(parent.clone(), link("/dot/hooks"));
    assert!(!plan(&f).contains(&Action::Backup(parent)));
}

#[test]
fn skill_backups_require_timestamps() {
    let mut f = fixture();
    let skills = f.layout.claude().join("skills");
    let personal = skills.join("mine.bak.keep");
    let backup = skills.join("mine.bak.20250101010101.1");
    f.entries.insert(personal.clone(), Entry::Directory);
    f.entries.insert(backup.clone(), Entry::Directory);
    let actions = plan(&f);
    assert!(actions.contains(&Action::Backup(backup)));
    assert!(!actions.contains(&Action::Backup(personal)));
}

#[test]
fn shared_skills_alias_keeps_one_manifest_entry_per_link() {
    let mut f = fixture();
    f.inventory.skills.push("demo".into());
    f.shared_skills_alias = true;
    let alias = f.layout.home.join(".agents/skills/demo");
    f.manifest = Some(
        targets(&f.layout, &f.inventory)
            .into_keys()
            .filter(|p| p != &alias)
            .collect(),
    );
    let actions = plan(&f);
    assert!(!actions.contains(&Action::Link(alias, "/kit/skills/demo".into())));
    assert!(!actions.contains(&Action::Write(f.layout.manifest())));
}

#[test]
fn skill_links_stay_grouped_in_manifest_order() {
    let mut f = fixture();
    f.inventory.skills = vec!["one".into(), "two".into()];
    let paths = plan(&f)
        .into_iter()
        .filter_map(|action| match action {
            Action::Link(path, _) => Some(path),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(paths[0], f.layout.claude().join("skills/one"));
    assert_eq!(paths[1], f.layout.home.join(".agents/skills/one"));
    assert_eq!(paths[2], f.layout.claude().join("skills/two"));
}

#[test]
fn retired_todo_skill_removes_only_manifest_links_to_the_old_kit() {
    let mut f = fixture();
    for base in [
        f.layout.claude(),
        f.layout.home.join(".agents"),
        f.layout.plugin(),
    ] {
        let path = base.join("skills/todo-panel");
        let remove = Action::Remove(path.clone());
        f.manifest = Some([path.clone()].into());
        f.entries.insert(path.clone(), link("/mine/todo-panel"));
        assert!(!plan(&f).contains(&remove));
        f.entries.insert(
            path,
            link("/home/me/.claude/ai-agent-orchestration/skills/todo-panel"),
        );
        assert!(plan(&f).contains(&remove));
        f.manifest = None;
        assert!(!plan(&f).contains(&remove));
    }
}
