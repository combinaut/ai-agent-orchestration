use super::*;

#[test]
fn linked_review_folder_is_backed_up_and_relinked() {
    let mut f = fixture();
    f.inventory.skills.push("review-prs".into());
    let shared = f.layout.home.join(".agents/skills/review-prs");
    let local = f.layout.claude().join("skills/review-prs");
    f.entries.insert(shared.clone(), Entry::Directory);
    f.entries.insert(
        local.clone(),
        Entry::Link {
            target: "../../.agents/skills/review-prs".into(),
            resolved: Some(shared.clone()),
            content: None,
        },
    );
    let actions = plan(&f);
    for path in [local, shared] {
        let target = "/kit/skills/review-prs";
        assert!(actions.windows(2).any(|w| w
            == [
                Action::Backup(path.clone()),
                Action::Link(path.clone(), target.into())
            ]));
        f.entries.insert(path, link(target));
    }
    let actions = plan(&f);
    assert!(!actions.iter().any(|a|matches!(a,Action::Backup(p)|Action::Link(p,_) if p.ends_with("review-prs")&&!p.starts_with(f.layout.plugin()))));
}
#[test]
fn foreign_skill_collisions_stay_unmanaged() {
    let mut f = fixture();
    for (name, entry) in [
        ("architect", Entry::Directory),
        ("coordinate", link("/elsewhere/coordinate")),
    ] {
        f.inventory.skills.push(name.into());
        let path = f.layout.home.join(".agents/skills").join(name);
        f.entries.insert(path.clone(), entry);
        assert!(f.skill_collision(&path));
        assert!(!links::managed(&f).contains(&path));
        assert!(!plan(&f).iter().any(
            |a| matches!(a,Action::Backup(p)|Action::Remove(p)|Action::Link(p,_) if *p==path)
        ));
    }
    f.shared_skills_alias = true;
    f.inventory.skills.push("review-prs".into());
    let path = f.layout.home.join(".agents/skills/review-prs");
    assert!(!links::managed(&f).contains(&path));
}
