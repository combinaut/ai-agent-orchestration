use super::*;
#[test]
fn unreadable_pr_excludes_only_that_key() {
    let (_root, paths) = setup_home();
    let row = json!({"title":"Ship","head":"a".repeat(40),"base":"main","lines":{}});
    let file = paths.orch.state("watchers").join("pulls.json");
    for (bad, errors) in [
        (row.clone(), json!(["pr:a/b#2"])),
        (json!(null), json!([])),
        (
            json!({"title":"Bad","base":"","head":"a".repeat(40),"lines":{}}),
            json!([]),
        ),
        (
            json!({"title":"Bad","base":"main","head":"x","lines":{}}),
            json!([]),
        ),
    ] {
        write_pulls(
            &paths,
            &json!({"before":{"prs":{"a/b#1":row,"a/b#2":bad},"unreadable":errors}}),
            true,
        );
        let list = pulls(&file, 1).unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].number, 1);
        assert!(crate::external::remote::pages::prs::fragment(&list).contains("1 unreadable"));
    }
}

#[test]
fn failed_search_is_not_an_empty_list() {
    let (_root, paths) = setup_home();
    write_pulls(
        &paths,
        &json!({"before":{"prs":{},"unreadable":["github:0"]}}),
        true,
    );
    assert!(pulls(&paths.orch.state("watchers").join("pulls.json"), 1).is_none());
}

#[test]
fn heartbeat_allows_a_tick_during_collection_only() {
    let (_root, paths) = setup_home();
    write_pulls(&paths, &json!({"before":{"prs":{}}}), true);
    let t = heartbeat(&paths.orch.state("watchers").join("pulls.heartbeat")).unwrap();
    for (delta, stale) in [(3600, true), (1, false)] {
        assert_eq!(
            Readings::default()
                .collect(&paths, &Values::default(), t - delta)
                .is_stale(),
            stale
        );
    }
}

#[test]
fn unreadable_pr_absent_from_file_is_counted() {
    let (_root, paths) = setup_home();
    write_pulls(
        &paths,
        &json!({"before":{"prs":{},"unreadable":["pr:a/b#1"]}}),
        true,
    );
    let list = pulls(&paths.orch.state("watchers").join("pulls.json"), 1).unwrap();
    assert_eq!(list.unreadable, 1);
    assert!(list.items.is_empty());
}

#[test]
fn list_entry_limit_refuses_an_oversized_input() {
    let (_root, paths) = setup_home();
    let rows: BTreeMap<_, _> = (0..4097)
        .map(|n| (format!("a/b#{n}"), json!(null)))
        .collect();
    write_pulls(&paths, &json!({"before":{"prs":rows}}), true);
    assert!(pulls(&paths.orch.state("watchers").join("pulls.json"), 1).is_none());
}
