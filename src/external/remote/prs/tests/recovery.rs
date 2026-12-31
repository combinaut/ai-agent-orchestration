use super::*;
#[test]
fn stale_list_or_heartbeat_never_proves_a_gate() {
    let (root, paths) = setup_home();
    let head = "e".repeat(40);
    let body = json!({"before":{"prs":{"example/shop#2":{"title":"Ship","owner":"fix/reader","head":head,"base":"main","lines":{"APPROVED":"yes"}}}}});
    let dir = paths.orch.state("watchers");
    let mut cache = Readings::default();
    write_gate(root.path(), "example/shop", 2, &head, "other", true);
    for file in ["pulls.json", "pulls.heartbeat"] {
        write_pulls(&paths, &body);
        let now =
            crate::external::remote::reading::heartbeat(&dir.join("pulls.heartbeat")).unwrap() + 1;
        let mut poll = |t| cache.collect(&paths, &Values::default(), t);
        let snap = poll(now);
        assert_eq!(snap.items[0].owner, "fix/reader");
        assert!(snap.items[0].gate.review);
        fs::write(dir.join(file), "{").unwrap();
        let stale = poll(now + 1);
        assert!(matches!(stale.status, PrsStatus::Stale { .. }));
        assert_eq!(stale.items[0].gate, PrGate::default());
        assert_eq!(poll(now + 2).failures, stale.failures);
    }
}

#[test]
fn mismatched_gate_head_never_earns_a_check() {
    let (root, paths) = setup_home();
    let head = "b".repeat(40);
    write_gate(root.path(), "example/shop", 2, &head, "other", true);
    let dir = gate_dir(root.path(), &head);
    write_json(
        &dir.join("defend.json"),
        &json!({"kind":"codex","session":"a","head":"a".repeat(40)}),
    );
    write_pulls(
        &paths,
        &json!({"before":{"prs":{"example/shop#2":{"title":"Ship","head":head,"base":"main","lines":{}}}}}),
    );
    let snap = Readings::default().collect(
        &paths,
        &Values::default(),
        crate::external::remote::reading::heartbeat(
            &paths.orch.state("watchers").join("pulls.heartbeat"),
        )
        .unwrap(),
    );
    assert!(!snap.items[0].gate.defense);
    assert_eq!(snap.failures[0].0, "Gate records");
}

#[test]
fn review_and_defense_fail_independently_on_the_same_head() {
    let (root, paths) = setup_home();
    let head = "c".repeat(40);
    let dir = gate_dir(root.path(), &head);
    write_pulls(
        &paths,
        &json!({"before":{"prs":{"example/shop#2":{"title":"Ship","head":head,"base":"main","lines":{}}}}}),
    );
    let mut cache = Readings::default();
    let mut poll = || {
        cache.collect(
            &paths,
            &Values::default(),
            crate::external::remote::clock::since_1970(),
        )
    };
    assert_eq!(poll().failures, vec![]);
    for file in ["reviews/PRR_1.json", "author.json", "defend.json"] {
        write_gate(root.path(), "example/shop", 2, &head, "other", true);
        let snap = poll();
        assert_eq!(
            snap.items[0].gate,
            PrGate {
                review: true,
                defense: true
            }
        );
        fs::remove_file(dir.join(file)).unwrap();
        let partial = poll();
        assert_eq!(partial.failures[0].0, "Gate records");
        assert_eq!(partial.items[0].gate.review, file == "defend.json");
        assert_eq!(partial.items[0].gate.defense, file != "defend.json");
    }
}

#[test]
fn review_head_and_author_head_match_the_pull() {
    let (root, paths) = setup_home();
    let head = "d".repeat(40);
    let dir = gate_dir(root.path(), &head);
    write_pulls(
        &paths,
        &json!({"before":{"prs":{"example/shop#2":{"title":"Ship","head":head,"base":"main","lines":{}}}}}),
    );
    for file in ["reviews/PRR_1.json", "author.json"] {
        write_gate(root.path(), "example/shop", 2, &head, "other", true);
        let path = dir.join(file);
        let data = fs::read_to_string(&path)
            .unwrap()
            .replace(&head, &"a".repeat(40));
        fs::write(path, data).unwrap();
        let snap = Readings::default().collect(
            &paths,
            &Values::default(),
            crate::external::remote::clock::since_1970(),
        );
        assert_eq!(
            snap.items[0].gate,
            PrGate {
                review: false,
                defense: true
            }
        );
    }
}

fn gate_dir(home: &Path, head: &str) -> std::path::PathBuf {
    records::dir_in(
        home,
        &Pr {
            repo: "example/shop".into(),
            number: 2,
        },
        head,
    )
    .unwrap()
}

#[test]
fn owners_follow_the_same_roster_through_herdr_outages() {
    use crate::{
        domain::{agents::name_format::NameFormat, remote::agents::Names},
        external::remote::todo,
    };
    let (_root, paths) = setup_home();
    write_pulls(
        &paths,
        &json!({"before":{"prs":{"example/shop#2":{"title":"Ship","owner":"w1","head":"a".repeat(40),"base":"main","lines":{}}}}}),
    );
    let values = Values::default();
    let mut roster = todo::Readings::default();
    let mut live = todo::Live::read(&paths, &mut []).unwrap();
    let mut names = Names::default();
    names
        .owners
        .workspaces
        .insert("w1".into(), "fix/reader".into());
    live.resolve(names);
    let mut poll = |input, now| {
        roster.collect(&paths, Some((&values, NameFormat::default())), input, now);
        let mut snap = Readings::default().collect(
            &paths,
            &values,
            crate::external::remote::clock::since_1970(),
        );
        roster.resolve_owners(&mut snap);
        snap
    };
    assert_eq!(poll(None, 1).items[0].owner, "Owner unavailable");
    assert_eq!(poll(Some(live), 2).items[0].owner, "fix/reader");
    let stale = poll(None, 3);
    assert_eq!(stale.items[0].owner, "fix/reader");
    assert!(stale.failures.contains(&("PR owners", 3)));
}
