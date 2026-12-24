//! Private profile and weekly cost rules for usage displays.
use jiff::{Timestamp, tz::TimeZone};
use orch::{Account, Provider, UsageSnapshot};
use serde_json::{Value, json};

#[test]
fn local_monday_and_last_session_row() {
    let now = "2026-12-21T04:30:00Z".parse::<Timestamp>().unwrap();
    let ledger = include_str!("fixtures/usage/usage-ledger.tsv");
    let snapshot =
        UsageSnapshot::saved(&Value::Null, &Value::Null, Some(ledger), now, TimeZone::UTC);
    let rows = snapshot.costs.unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].workspace, "tools");
    assert_eq!(rows[0].amount, Some(3.25));
    assert_eq!(rows[1].workspace, "unknown");
    assert_eq!(rows[2].amount, None);
    assert_eq!(rows[2].missing, 1);
}

#[test]
fn scoped_limits_require_matching_account() {
    let now = Timestamp::from_second(10000).unwrap();
    let mut config = json!({"oauthAccount":{"organizationType":"claude_max","organizationRateLimitTier":"default_claude_max_5x","accountUuid":"one","emailAddress":"bad\n@here"},
"cachedUsageUtilization":{"accountUuid":"one","fetchedAtMs":10_000_000,"utilization":{"limits":[{"kind":"weekly_scoped","scope":{"model":{"display_name":"Fable"}},"percent":25,"resets_at":11000}]}}});
    let read = |v: &Value| UsageSnapshot::saved(&Value::Null, v, None, now, TimeZone::UTC);
    let snapshot = read(&config);
    assert_eq!(snapshot.claude.plan, Some("Max 5x"));
    assert!(snapshot.claude.email.is_none());
    assert_eq!(snapshot.scoped[0].label, "Fable");
    assert!(snapshot.rows(Provider::Claude, true)[0].used.is_none());
    config["oauthAccount"]["accountUuid"] = "two".into();
    assert!(read(&config).scoped.is_empty());
}

#[test]
fn identity_timeout_and_sign_out() {
    let mut account = Account::default();
    account.update_codex(&Value::Null, &json!({"account":{"email":"x@example.org"}}));
    account.update_codex(&json!({"rateLimits":{"planType":"prolite"}}), &Value::Null);
    assert_eq!(account.email.as_deref(), Some("x@example.org"));
    assert_eq!(account.plan, Some("Pro Lite"));
    account.update_codex(&Value::Null, &json!({"account":null}));
    assert!(account.email.is_none());
}

#[test]
fn missing_windows_and_idle_groups() {
    let mut s = UsageSnapshot::default();
    s.refresh(&json!({"limits":{"claude":[{"label":"5-hour","used":10,"reset":19000,"duration":18000,"observed":10000}],"gemini":[{"label":"other","used":0,"quota_group":"other"}]}}));
    assert_eq!(s.rows(Provider::Gemini, false).len(), 2);
    assert_eq!(
        s.rows(Provider::Claude, false)[0].reserve(10000.),
        Some(40.)
    );
    s.refresh(&Value::Null);
    let rows = s.rows(Provider::Claude, false);
    assert_eq!(rows[0].label, "5-hour");
    assert_eq!(rows[0].used, None);
}

#[test]
fn saved_hides_idle_agy_groups() {
    let now = Timestamp::from_second(10_000).unwrap();
    let cache = json!({"limits":{"gemini":[
        {"label":"other","used":0,"quota_group":"other","observed":10_000},
        {"label":"5-hour","used":10,"reset":19_000,"duration":18_000,"observed":10_000,"quota_group":"main"}
    ]}});
    let s = UsageSnapshot::saved(&cache, &Value::Null, None, now, TimeZone::UTC);
    let labels: Vec<_> = s
        .rows(Provider::Gemini, false)
        .into_iter()
        .map(|w| w.label)
        .collect();
    assert_eq!(labels, ["5-hour", "Weekly"]);
}
