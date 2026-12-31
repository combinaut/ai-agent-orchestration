use super::*;

#[test]
fn single_oversize_group_keeps_fitting_rows_and_never_says_empty() {
    let workers: Vec<_> = (0..127)
        .map(|i| {
            row(
                &format!("w{i}"),
                &format!("WorkerName-{i}-{}", "Long".repeat(12)),
                Role::Worker,
                3,
            )
        })
        .collect();
    let group = AgentGroup {
        band: 3,
        architect: Some(row("a0", "SoloArchitect", Role::Architect, 3)),
        workers,
    };
    let frag = fragment(&snap_with(SourceStatus::Live, None, vec![group], false));
    assert!(frag.len() <= MAX_FRAGMENT_BYTES, "len={}", frag.len());
    assert!(!frag.contains("No agents running"), "{frag}");
    assert!(
        frag.contains("SoloArchitect") && frag.contains("more agents not shown"),
        "{frag}"
    );
}
