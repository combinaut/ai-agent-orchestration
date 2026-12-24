use super::{WEEK, Window, window::epoch};
use serde_json::Value;

/// Display-only account data.
#[derive(Default, Clone)]
pub struct Account {
    /// Recognized subscription tier.
    pub plan: Option<&'static str>,
    /// Printable address from the signed-in profile.
    pub email: Option<String>,
}

fn email(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    (s.contains('@')
        && s.chars().count() <= 254
        && s.chars()
            .all(|c| !c.is_control() && (c == ' ' || !c.is_whitespace())))
    .then(|| s.into())
}

pub(super) fn claude(config: &Value) -> Account {
    let a = &config["oauthAccount"];
    let plan = match a["organizationType"].as_str() {
        Some("claude_pro") => Some("Pro"),
        Some("claude_team") => Some("Team"),
        Some("claude_enterprise") => Some("Enterprise"),
        Some("claude_max") => Some(match a["organizationRateLimitTier"].as_str() {
            Some("default_claude_max_5x") => "Max 5x",
            Some("default_claude_max_20x") => "Max 20x",
            _ => "Max",
        }),
        _ => None,
    };
    Account {
        plan,
        email: email(&a["emailAddress"]),
    }
}

fn scoped_window(v: &Value, at: f64) -> Option<Window> {
    if v["kind"] != "weekly_scoped" {
        return None;
    }
    let name = v["scope"]["model"]["display_name"]
        .as_str()
        .filter(|s| !s.is_empty())?;
    Some(Window {
        label: name.into(),
        used: v["percent"].as_f64().filter(|p| (0.0..=100.).contains(p)),
        duration: Some(WEEK),
        observed: Some(at),
        reset: epoch(&v["resets_at"]),
        ..Window::default()
    })
}

pub(super) fn scoped(config: &Value, now: f64) -> Vec<Window> {
    let u = &config["cachedUsageUtilization"];
    let owner = &config["oauthAccount"]["accountUuid"];
    let Some(at) = u["fetchedAtMs"].as_f64() else {
        return Vec::new();
    };
    if owner.as_str().is_none_or(str::is_empty) || owner != &u["accountUuid"] {
        return Vec::new();
    }
    u["utilization"]["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| scoped_window(v, at / 1000.))
        .filter(|w| w.current(now))
        .take(8)
        .collect()
}

fn plan(v: &Value) -> Option<&'static str> {
    Some(match v.as_str()? {
        "free" => "Free",
        "go" => "Go",
        "plus" => "Plus",
        "pro" => "Pro",
        "prolite" => "Pro Lite",
        "promax" => "Pro Max",
        "team" => "Team",
        "business" => "Business",
        "enterprise" => "Enterprise",
        "edu" => "Edu",
        _ => return None,
    })
}

impl Account {
    /// Merges quota and identity replies. A confirmed sign-out clears the account.
    pub fn update_codex(&mut self, quota: &Value, identity: &Value) {
        let account = identity.get("account");
        if account.is_some_and(Value::is_null) {
            *self = Self::default();
            return;
        }
        if account.is_none() && quota.is_null() {
            return;
        }
        self.plan = plan(&quota["rateLimits"]["planType"])
            .or_else(|| plan(&identity["account"]["planType"]));
        if let Some(a) = account {
            self.email = email(&a["email"]);
        }
    }
}
