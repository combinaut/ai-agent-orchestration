use super::*;
#[test]
fn read_reserves_two_seconds() {
    let end = github::now();
    let cfg = super::super::Values::from([
        ("ORCH_AUDIT_PAGE_PRS", "1".into()),
        ("ORCH_AUDIT_PAGE_NODES", "1".into()),
    ]);
    let poll = Poll::new(&cfg, end).unwrap();
    assert!(poll.can_read(end.after(-3.)));
    assert!(!poll.can_read(end.after(-2.)));
    assert!(!poll.can_read(end));
}
#[test]
fn unresolved_node_is_specific_to_departures() {
    let error = "Could not resolve to a node";
    let page = json!({"errors":[{"message":"busy"},{"message":error}]});
    assert_eq!(unresolved(&page, &json!({"id":"pr"})), Some(error));
    assert_eq!(unresolved(&page, &json!({"q":"search"})), None);
    assert_eq!(unresolved(&page, &json!({"id":"pr","cursor":"next"})), None);
    assert_eq!(
        unresolved(&json!({"errors":[{"message":"busy"}]}), &json!({"id":"pr"})),
        None
    );
}
