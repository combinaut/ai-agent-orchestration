fn refused(f: &Facts) -> bool {
    matches!(plan(f).as_slice(), [Action::Refuse(_)])
}

#[test]
fn local_work_blocks_all_changes() {
    for checkout in [Checkout::Dirty, Checkout::Unpublished, Checkout::NoUpstream] {
        assert!(refused(&Facts {
            checkout,
            ..fixture()
        }));
    }
    assert!(refused(&Facts {
        lock: Some(23),
        ..fixture()
    }));
}

#[test]
fn links_only_requires_manifest_and_skips_settings() {
    let mut f = Facts {
        links_only: true,
        ..fixture()
    };
    assert!(refused(&f));
    f.manifest = Some(BTreeSet::new());
    let actions = plan(&f);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, Action::Merge(..) | Action::Register(_)))
    );
    assert!(!actions.contains(&Action::Write(f.settings.path.clone())));
    assert!(!actions.contains(&Action::Write(f.layout.claude().join("CLAUDE.md"))));
    assert!(actions.contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}
