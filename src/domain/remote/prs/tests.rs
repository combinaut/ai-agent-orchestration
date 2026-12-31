use super::*;

fn raw_pr(repo: &str, number: u64, title: &str, kinds: &[&str]) -> RawPr {
    RawPr {
        repo: repo.into(),
        number,
        title: title.into(),
        head: "a".repeat(40),
        base: "main".into(),
        owner: Some("Harbor".into()),
        kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
        failures: Vec::new(),
        gate: PrGate::default(),
    }
}

#[test]
fn projects_states_sorting_gate_labels_and_github_urls() {
    let mut failing = raw_pr("Example/Shop", 214, "Fix\u{061C}\u{202E}checkout", &["RED"]);
    failing.failures = vec!["CI/Linux tests".into(), "lint".into()];
    failing.gate = PrGate {
        review: true,
        defense: true,
    };
    let approved = raw_pr("example/shop", 210, "Ship clean docs", &["APPROVED"]);
    let snap = project(&[approved, failing], 1_767_180_000).unwrap();
    assert_eq!(snap.status, PrsStatus::Live);
    assert_eq!(snap.items[0].number, 214);
    assert_eq!(snap.items[0].state, PrState::ChecksFailing);
    assert_eq!(
        snap.items[0].url,
        "https://github.com/example/shop/pull/214"
    );
    assert_eq!(
        snap.items[0].gate,
        PrGate {
            review: true,
            defense: true
        }
    );
    assert_eq!(snap.items[0].failures, vec!["CI/Linux tests", "lint"]);
    assert!(!snap.items[0].title.contains(['\u{061C}', '\u{202E}']));
    assert_eq!(snap.items[1].state, PrState::Approved);
    assert_eq!(snap.items[1].gate, PrGate::default());
}

#[test]
fn keeps_normal_names_whole_and_hides_only_path_like_owners() {
    let mut good = raw_pr("example/shop", 1, "Title", &[]);
    good.owner = Some("fix/reader".into());
    let mut bad = raw_pr("example/shop", 2, "Title", &[]);
    bad.owner = Some("/Users/owner/work".into());
    let snap = project(&[good, bad], 1000).unwrap();
    assert_eq!(snap.items[0].owner, "fix/reader");
    assert!(!snap.items[1].owner.contains("/Users/"));
}

#[test]
fn rejects_invalid_repo_keys_instead_of_building_unsafe_urls() {
    let bad = raw_pr("../evil", 1, "Bad", &[]);
    assert!(project(&[bad], 1000).is_err());
    assert!(parse_pr_key("javascript:alert(1)#2").is_none());
    assert!(parse_pr_key("example/shop#42").is_some());
}

#[test]
fn stable_ids_survive_reordering_and_cap_counts_omitted() {
    let rows: Vec<RawPr> = (1..=70)
        .map(|n| raw_pr("example/shop", n, &format!("PR {n}"), &[]))
        .collect();
    let full = project(&rows, 1000).unwrap();
    let shifted = project(&rows[1..], 1000).unwrap();
    assert_eq!(full.items.len(), MAX_PRS);
    assert_eq!(full.omitted, 6);
    assert_eq!(full.items[1].id, shifted.items[0].id);
    assert_ne!(full.items[0].id, full.items[1].id);
}

#[test]
fn stale_transition_preserves_last_ok_and_differs_from_live() {
    let live = project(&[raw_pr("example/shop", 7, "Fix", &[])], 1000).unwrap();
    let stale = mark_stale(&live, 1200);
    assert_eq!(stale.status, PrsStatus::Stale { last_ok_utc: 1000 });
    assert!(!live.same_view(&stale));
}

#[test]
fn old_head_approval_is_distinct_even_with_an_approval_line() {
    assert_eq!(
        classify(&["APPROVED-OLDHEAD".into(), "APPROVED".into()]),
        PrState::ApprovedOldHead
    );
}

#[test]
fn a_source_warning_alone_changes_the_view() {
    let live = empty(1000);
    let mut partial = live.clone();
    partial.failures.push(("Gate records", 1000));
    assert!(!live.same_view(&partial));
}
