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

#[test]
fn app_js_bounds_open_and_probe_and_offers_reload_after_retries() {
    let js = include_str!("../../../app.js");
    assert!(js.contains("OPEN_TIMEOUT_MS") && js.contains("PROBE_TIMEOUT_MS"));
    assert!(js.contains("new AbortController()") && js.contains("Reconnecting…"));
    assert!(js.contains("Reload") && js.contains("location.reload()"));
    assert!(!js.contains("row.classList.add(\"on\"), row.setAttribute"));
}
