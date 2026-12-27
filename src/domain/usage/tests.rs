use super::{Cache, Provider, Quota, Response, Rollouts, Samples, line};
use crate::domain::settings::Values;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

fn window(used: f64) -> Value {
    json!({"label":"5-hour","used":used,"reset":19000,"observed":10000,"duration":18000})
}

fn quota(used: f64) -> Quota {
    let settings = Values::from([
        ("ORCH_HERDR_QUOTA_POPUP", "1".into()),
        ("ORCH_PROVIDERS", "claude,codex,gemini".into()),
        ("ORCH_GEMINI_WORKER_MODEL", "gemini-test".into()),
        ("ORCH_GEMINI_SMART_MODEL", String::new()),
    ]);
    let mut unrelated = window(100.);
    unrelated["quota_group"] = "Claude and GPT models".into();
    let data = json!({"limits":{"claude":[window(used)],"codex":[window(35.)],"gemini":[window(15.),unrelated]}});
    Quota::new(&data, &settings).unwrap()
}

#[test]
fn threshold_and_worker_groups() {
    let mut state = json!({});
    let info = quota(75.).stage(&mut state, "s", 10000.).unwrap();
    assert_eq!(info["provider"], "gemini");
    assert!(info["suggestion"].is_null());
    let alert = quota(85.).stage(&mut state, "s", 10000.).unwrap();
    assert_eq!(alert["suggestion"], "gemini");
    assert_eq!(alert["key"], r#"["claude", 18000, null, null, 19000.0]"#);
}

#[test]
fn poll_and_claim_are_separate() {
    let mut state = json!({});
    assert!(Quota::poll(&mut state, 10000.));
    assert!(!Quota::poll(&mut state, 10119.));
    assert!(Quota::poll(&mut state, 10120.));
    let q = quota(85.);
    let a = q.stage(&mut state, "s", 10120.).unwrap();
    assert_eq!(q.stage(&mut state, "s", 10120.), Some(a.clone()));
    assert!(Quota::claim(&mut state, "s", &a, 10120.));
    assert!(!Quota::claim(&mut state, "s", &a, 10120.));
    assert!(Quota::respond(
        &mut state,
        "s",
        &a,
        Response::Remind,
        10120.
    ));
    assert_ne!(
        q.stage(&mut state, "s", 13719.).unwrap()["provider"],
        "claude"
    );
    assert_eq!(
        q.stage(&mut state, "s", 13720.).unwrap()["provider"],
        "claude"
    );
}

#[test]
fn stale_suggestion_and_later_avoidance() {
    let mut state = json!({"worker_preference":{"avoid":"claude","until":21000}});
    let q = quota(85.);
    let a = q.stage(&mut state, "s", 10000.).unwrap();
    assert!(Quota::claim(&mut state, "s", &a, 10000.));
    state["worker_avoidances"] = json!({"gemini":10100,"codex":22000});
    assert!(!Quota::respond(
        &mut state,
        "s",
        &a,
        Response::Apply,
        10000.
    ));
    assert!(Quota::respond(&mut state, "s", &a, Response::Apply, 10100.));
    assert_eq!(
        state["worker_avoidances"],
        json!({"claude":21000.,"codex":22000.})
    );
    assert!(state.get("worker_preference").is_none());
}

#[test]
fn freshest_window_then_highest_percentage() {
    let mut samples = Samples::default();
    for (at, pct, reset) in [
        (29999, 100, 40000),
        (26000, 90, 50000),
        (29000, 70, 50000),
        (30001, 98, 60000),
        (8399, 100, 60000),
    ] {
        samples.record(
            &json!({"seven_day_resets_at":reset,"seven_day_pct":pct}),
            f64::from(at),
            30000.,
        );
    }
    assert_eq!(
        samples.weekly(30000., TimeZone::UTC),
        "weekly: 90% resets 1970-01-01 13:53 (reading 1h06m old)"
    );
}

#[test]
fn weekly_selection_age_and_rounding() {
    let mut w = window(42.5);
    w["label"] = "Weekly".into();
    let data = json!({"limits":{"claude":[w],"codex":[{"label":"Weekly","bucket_id":"x","used":13,"observed":10000}],"gemini":[{"label":"Weekly","used":0,"observed":10001}]}});
    assert_eq!(
        line(&Provider::ALL, &data, 10000., false, false),
        "C 42% · X ? · G ?"
    );
    assert_eq!(
        line(&Provider::ALL, &data, 31601., false, false),
        "C ? · X ? · G 0%"
    );
}

#[test]
fn gemini_failures_throttle_and_keep_success() {
    let mut cache = Cache::parse(&json!({"limits":{"gemini":[window(30.)]}}));
    cache.gemini(&Value::Null, 10000., 10000.);
    assert!(!cache.due(10299.));
    assert!(cache.due(10300.));
    assert_eq!(cache.limits(Provider::Gemini).len(), 1);
}

#[test]
fn rollout_and_live_bucket_share_identity() {
    let mut tails = Rollouts::default();
    tails.record(br#"{"timestamp":9999,"payload":{"type":"token_count","rate_limits":{"limit_id":"x","primary":{"window_minutes":300,"used_percent":53,"resets_at":20000}}}}"#,10000.);
    let live = json!({"rateLimitsByLimitId":{"x":{"limitName":"X","primary":{"windowDurationMins":300,"usedPercent":1,"resetsAt":20000}}}});
    let mut cache = Cache::default();
    cache.codex(Some(&live), 10000., || tails);
    let items = cache.limits(Provider::Codex);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "X 5-hour");
    assert_eq!(items[0].used, Some(1.));
}

#[test]
fn incomplete_or_expired_live_windows_keep_rollout_reading() {
    for (used, reset) in [
        (Value::Null, json!(20000)),
        (json!(1), Value::Null),
        (json!(1), json!(10000)),
    ] {
        let mut tails = Rollouts::default();
        tails.record(br#"{"timestamp":9999,"payload":{"type":"token_count","rate_limits":{"primary":{"window_minutes":300,"used_percent":53,"resets_at":20000}}}}"#, 10000.);
        let live = json!({"rateLimits":{"primary":{"windowDurationMins":300,"usedPercent":used,"resetsAt":reset}}});
        let mut cache = Cache::default();
        cache.codex(Some(&live), 10000., || tails);
        let reading = &cache.limits(Provider::Codex)[0];
        assert_eq!(reading.used, Some(53.));
        assert_eq!(reading.reset, Some(20000.));
    }
}

#[test]
fn reset_timestamp_accepts_space_before_offset() {
    use super::window::epoch;
    assert_eq!(epoch(&json!("1970-01-01T10:00:00 +01:00")), Some(32400.));
}

#[test]
fn out_of_range_sample_reset_is_unknown() {
    let mut samples = Samples::default();
    samples.record(
        &json!({"seven_day_pct": 75, "seven_day_resets_at": 1e300}),
        10000.,
        10000.,
    );
    assert_eq!(samples.weekly(10000., TimeZone::UTC), "weekly: unknown");
}

#[test]
fn last_duplicate_ledger_column_wins() {
    let text = "session_id\tworkspace_label\tcost_usd\tworkspace_label\ns1\tfirst\t2\tlast\n";
    assert_eq!(super::ledger(text), "last: 1 session $2.00");
}

#[test]
fn leading_empty_ledger_header_ignores_data() {
    let text = "\r\nsession_id\tworkspace_label\tcost_usd\r\ns1\ttools\t2\r\n";
    assert_eq!(super::ledger(text), "ledger: no sessions yet");
}

#[test]
fn ledger_cost_allows_underscores_between_digits() {
    let text = "session_id\tworkspace_label\tcost_usd\ns1\ttools\t1_000\ns2\ttools\t1__000\n";
    assert_eq!(
        super::ledger(text),
        "tools: 2 sessions $1000.00 (1 without cost)"
    );
}
