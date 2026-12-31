use super::*;
use crate::domain::remote::prs::{
    PrGate, PrState, RawPr, empty, project, unavailable, unconfigured,
};
use std::time::Duration;

fn sample_raw(number: u64, title: &str) -> RawPr {
    RawPr {
        repo: "example/shop".into(),
        number,
        title: title.into(),
        head: "a".repeat(40),
        base: "main".into(),
        owner: Some("Harbor".into()),
        kinds: vec!["RED".into()],
        failures: vec!["lint".into()],
        gate: PrGate {
            review: true,
            defense: true,
        },
    }
}

#[test]
fn renders_gate_without_sweep_on_mac_and_includes_quiet_merge_note() {
    let snap = project(
        &[sample_raw(214, "Fix <script>alert(1)</script>")],
        1_767_180_000,
        None,
    )
    .unwrap();
    let html = fragment(&snap);
    assert!(html.contains("id=\"prs-root\""));
    assert!(html.contains("Gate: Review ✓ · Defense ✓"));
    assert!(!html.contains("sweep on Mac"));
    assert!(html.contains("CI and the sweep are checked again at the merge."));
    assert!(html.contains("example/shop#214 · Harbor"));
    assert!(html.contains("https://github.com/example/shop/pull/214"));
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(!html.contains("style="));
}

#[test]
fn empty_unavailable_stale_and_unconfigured_are_distinct() {
    let e = fragment(&empty(1_767_180_000));
    let u = fragment(&unavailable(1_767_180_000));
    let c = fragment(&unconfigured(1_767_180_000));
    let s = fragment(
        &project(
            &[sample_raw(5, "Old PR")],
            1_767_181_000,
            Some(1_767_180_000),
        )
        .unwrap(),
    );
    assert!(e.contains("No open pull requests"));
    assert!(u.contains("Pull requests unavailable"));
    assert!(!u.contains("No open pull requests"));
    assert!(c.contains("Set pr.author in orch settings"));
    assert!(s.contains("PR data from"));
    assert!(!s.contains("Updated"));
}

#[test]
fn caps_prs_fragment_within_10_kib() {
    let rows: Vec<RawPr> = (1..=64)
        .map(|n| sample_raw(n, &"Very long PR title text ".repeat(6)))
        .collect();
    let snap = project(&rows, 1_767_180_000, None).unwrap();
    let html = fragment(&snap);
    assert!(html.len() <= MAX_PRS_FRAGMENT_BYTES, "len={}", html.len());
    assert!(html.contains("more PRs not shown"));
}

#[test]
fn full_page_renders_split_shell_and_ipad_detail_without_buttons() {
    let snap = project(&[sample_raw(42, "Ship feature")], 1_767_180_000, None).unwrap();
    let signed = Signed {
        csrf: "tok",
        left: Duration::from_secs(200),
    };
    let html = page(&signed, &snap, 3, fragment(&snap)).into_string();
    assert!(html.contains("id=\"d\""));
    assert!(html.contains("id=\"d-meta\""));
    assert!(html.contains("Review ✓ · Defense ✓"));
    assert!(!html.contains("<button"));
    assert_eq!(snap.items[0].state, PrState::ChecksFailing);
}

#[test]
fn clear_requires_live_zero_in_both_columns() {
    let mut snap = empty(1);
    snap.omitted = 1;
    for view in [&snap, &crate::domain::remote::prs::mark_stale(&empty(1), 2)] {
        assert!(!fragment(view).contains("No open pull requests"));
        assert!(
            !detail_html(view)
                .into_string()
                .contains("No open pull requests")
        );
    }
}

#[test]
fn stale_approval_has_no_green_dot() {
    let mut row = sample_raw(1, "Title");
    row.kinds = vec!["APPROVED".into()];
    let snap = project(&[row], 2, Some(1)).unwrap();
    for html in [fragment(&snap), detail_html(&snap).into_string()] {
        assert!(!html.contains("class=\"g\""));
    }
}

#[test]
fn source_outage_removes_gate_proof_in_both_columns() {
    let live = project(&[sample_raw(1, "Ship")], 1, None).unwrap();
    let mut stale = crate::domain::remote::prs::mark_stale(&live, 2);
    stale.failures = vec![("Settings", 2)];
    for html in [fragment(&stale), detail_html(&stale).into_string()] {
        assert!(html.contains("Settings unavailable since"));
        assert!(!html.contains('✓'));
    }
}
