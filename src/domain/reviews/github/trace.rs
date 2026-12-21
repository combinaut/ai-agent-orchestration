use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

static LIMIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)secondary rate limit|rate.?limit(?: already)? exceeded|abuse detection")
        .unwrap_or_else(|_| unreachable!())
});
static OMIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
r"^\* body is too long(?: \(\d+ bytes\) to print, skipping \(longer than \d+ bytes\)|, skipping \(contains more than \d+ bytes\))$"
).unwrap_or_else(|_| unreachable!())
});

#[derive(Default)]
pub(super) struct Trace<'a> {
    headers: HashMap<String, &'a str>,
    status: u16,
    pub message: String,
}
impl<'a> Trace<'a> {
    pub(super) fn parse(stderr: &'a str) -> Self {
        let mut trace = Self::default();
        if !stderr.lines().any(|s| starts(s, &["* ", "> ", "< "])) {
            trace.message = stderr.trim().into();
            return trace;
        }
        let mut rest = stderr;
        let mut messages = Vec::new();
        while let Some(line) = take_line(&mut rest) {
            if let Some(code) = status(line) {
                trace.status = code;
                trace.response(&mut rest);
            } else if starts(line, &["gh:", "GraphQL:", "error:", "HTTP "]) {
                messages.push(line);
            }
        }
        trace.message = stderr
            .lines()
            .rev()
            .find(|s| s.starts_with("* Request took "))
            .and_then(|line| stderr.rsplit_once(line))
            .map_or_else(|| messages.join("\n"), |(_, tail)| tail.trim().into());
        trace
    }
    fn response(&mut self, rest: &mut &'a str) {
        self.headers.clear();
        while let Some(line) = rest.lines().next() {
            let Some((name, value)) = line.strip_prefix("< ").and_then(|s| s.split_once(':'))
            else {
                break;
            };
            if !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            {
                break;
            }
            self.headers.insert(name.to_ascii_lowercase(), value.trim());
            take_line(rest);
        }
        self.body(rest);
    }
    fn body(&self, rest: &mut &str) {
        if rest.lines().next() != Some("") {
            return;
        }
        *rest = rest.trim_start_matches(['\r', '\n']);
        if !self
            .headers
            .get("content-type")
            .is_some_and(|s| s.to_ascii_lowercase().contains("json"))
        {
            *rest = "";
            return;
        }
        if rest.lines().next().is_some_and(|s| OMIT.is_match(s)) {
            take_line(rest);
            return;
        }
        let mut body =
            serde_json::Deserializer::from_str(rest).into_iter::<&serde_json::value::RawValue>();
        if !matches!(body.next(), Some(Ok(_))) {
            *rest = "";
            return;
        }
        *rest = &rest[body.byte_offset()..];
        take_line(rest);
    }
    pub(super) fn limited(&self) -> bool {
        self.status == 429 || LIMIT.is_match(&self.message)
    }
    pub(super) fn delay(&self, now: f64) -> Option<f64> {
        let after = self
            .headers
            .get("retry-after")
            .and_then(|s| s.parse().ok().or_else(|| date(s).map(|d| d - now)));
        if let Some(delay) = after.and_then(capped) {
            return Some(delay);
        }
        if self.headers.get("x-ratelimit-remaining") != Some(&"0") {
            return None;
        }
        capped(self.headers.get("x-ratelimit-reset")?.parse::<f64>().ok()? - now)
    }
}
fn date(text: &str) -> Option<f64> {
    let stamp = jiff::fmt::rfc2822::parse(text).ok()?;
    Some(stamp.timestamp().as_duration().as_secs_f64())
}
fn capped(value: f64) -> Option<f64> {
    (value.is_finite() && value >= 0.).then(|| value.min(3600.))
}
fn starts(line: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| line.starts_with(p))
}
fn take_line<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let line = rest.lines().next()?;
    *rest = rest.split_once('\n').map_or("", |(_, s)| s);
    Some(line)
}
fn status(s: &str) -> Option<u16> {
    let (version, tail) = s.strip_prefix("< HTTP/")?.split_once(' ')?;
    if !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    tail.split_whitespace().next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delay_bounds() {
        for (header, delay) in [
            ("Retry-After: 86400", Some(3600.)),
            ("Retry-After: Thu, 01 Jan 1970 00:02:00 GMT", Some(20.)),
            ("Retry-After: Thu, 01 Jan 1970 00:00:00 GMT", None),
            ("X-RateLimit-Reset: 125", None),
            (
                "X-RateLimit-Remaining: 0\n< X-RateLimit-Reset: 125",
                Some(25.),
            ),
        ] {
            assert_eq!(
                Trace::parse(&format!("< HTTP/2 403\n< {header}")).delay(100.),
                delay
            );
        }
    }

    #[test]
    fn delimited_bodies_allow_another_response() {
        for body in [
            r#"{"body":"< HTTP/2 429"}"#,
            "* body is too long (200000 bytes) to print, skipping (longer than 100000 bytes)",
            "* body is too long, skipping (contains more than 100000 bytes)",
        ] {
            let trace = format!(
                "< HTTP/2 200\n< Content-Type: application/json\n\n{body}\n* Request took 1ms\n< HTTP/2 429\n< Retry-After: 5\n"
            );
            let parsed = Trace::parse(&trace);
            assert_eq!(parsed.delay(0.), Some(5.));
            assert!(parsed.limited());
        }
    }
}
