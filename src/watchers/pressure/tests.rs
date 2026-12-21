
use super::*;
#[test]
fn missing_metric_keeps_active_flag() {
    let mut snap = Snapshot {
        mode: Mode::Host,
        metrics: Metrics::from([("free", Some(10.))]),
        limits: vec![("free", "PRESSURE", 20.)],
        ratio: 1.5,
        top: String::new(),
    };
    let (s, a) = step(&State::default(), &snap, 0);
    assert_eq!(a[0].reason, "danger");
    snap.metrics.clear();
    let (s, a) = step(&s, &snap, 1);
    assert_eq!(a[0].text, "HOST READFAIL free");
    assert!(s.active.contains_key("free"));
    snap.metrics.insert("free", Some(20.));
    assert_eq!(step(&s, &snap, 2).1[1].text, "HOST RECOVERED");
}
