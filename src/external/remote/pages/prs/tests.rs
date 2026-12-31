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
    assert!(html.contains("Review ✓ · Defense ✓"));
    assert!(!html.contains("sweep on Mac"));
    assert!(html.contains("CI and the sweep are checked again at the merge."));
    assert!(html.contains("example/shop#214"));
    assert!(html.contains("Harbor"));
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
fn all_projected_rows_fit_with_escaped_fields() {
    let rows: Vec<RawPr> = (1..=65)
        .map(|n| {
            let mut row = sample_raw(u64::MAX - n, &"\"".repeat(160));
            row.repo = format!("a/{}", "b".repeat(254));
            row.owner = Some("\"".repeat(64));
            row.base = "\"".repeat(80);
            row.failures = vec!["\"".repeat(64); 4];
            row
        })
        .collect();
    let full = project(&rows[..64], 1_767_180_000, None).unwrap();
    assert!(!fragment(&full).contains("not shown"));
    let snap = project(&rows, 1_767_180_000, None).unwrap();
    let html = fragment(&snap);
    assert!(html.len() <= MAX_PRS_FRAGMENT_BYTES, "len={}", html.len());
    assert_eq!(html.matches("<article ").count(), 64);
    assert!(html.contains("+1 more PRs not shown"));
    assert!(html.contains("data-failures="));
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

#[test]
fn oversized_fragment_reports_the_limit() {
    let mut snap = project(&[sample_raw(1, "Title")], 1, None).unwrap();
    snap.items[0].title = "x".repeat(MAX_PRS_FRAGMENT_BYTES);
    assert!(fragment(&snap).contains("Pull request list too large"));
}

#[test]
fn unreadable_rows_do_not_prove_an_empty_list() {
    let mut snap = empty(1);
    let before = snap.clone();
    snap.unreadable = 1;
    assert!(!snap.same_view(&before));
    for html in [fragment(&snap), detail_html(&snap).into_string()] {
        assert!(html.contains("1 unreadable"));
        assert!(!html.contains("0 open"));
        assert!(html.contains("Pull requests unavailable"));
        assert!(!html.contains("No open pull requests"));
    }
}

#[test]
fn failing_checks_appear_in_the_selected_detail() {
    let snap = project(&[sample_raw(8, "First"), sample_raw(9, "Second")], 1, None).unwrap();
    assert!(!fragment(&snap).contains("Failing: "));
    assert_eq!(
        detail_html(&snap)
            .into_string()
            .matches("<dd>lint</dd>")
            .count(),
        1
    );
}

#[test]
fn empty_list_with_failed_sources_is_unavailable() {
    let mut snap = empty(1);
    snap.failures = vec![("PR owners", 1)];
    assert!(fragment(&snap).contains("Partial data"));
    assert!(fragment(&snap).contains("Pull requests unavailable"));
}
