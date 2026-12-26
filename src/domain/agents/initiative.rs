use jiff::civil::DateTime;
use regex::Regex;

pub(crate) fn filled(text: &str) -> bool {
    let label = "Big picture changes since last handoff";
    let placeholder = "<what changed in `initiative_<initiative>.md`, or none>";
    let markup = [' ', '\t', '*', '_', '`'];
    text.lines()
        .filter_map(|s| s.split_once(':'))
        .any(|(key, value)| {
            let value = value.trim_matches(markup);
            key.trim_start()
                .trim_start_matches("- ")
                .trim_matches(markup)
                == label
                && !value.is_empty()
                && value != placeholder
        })
}

fn stamp(re: &Regex, line: &str) -> Option<DateTime> {
    let raw = re.captures(line)?.get(1)?.as_str();
    if raw.len() == 10 {
        return Some(raw.parse::<jiff::civil::Date>().ok()?.at(0, 0, 0, 0));
    }
    DateTime::strptime("%Y-%m-%d %H:%M", raw).ok()
}

#[derive(Default)]
struct Page {
    stage: Option<DateTime>,
    latest: Option<DateTime>,
    plan: bool,
    marked: bool,
}

fn parse(text: &str) -> Result<Page, regex::Error> {
    let heading = Regex::new(r"^ {0,3}(#{1,2})[ \t]+(.*)$")?;
    let section = Regex::new(r"^(the plan|current stage|log)\b")?;
    let active = Regex::new(
        r"^ {0,3}(?:[0-9]{1,9}[a-zA-Z]?[.)][ \t]+|\|?[ \t]*[0-9]{1,9}[a-zA-Z]?[ \t]*\|)(?:.*[ \t|])?[*_`]*<- WE ARE HERE[*_`]*(?:[ \t|]|$)",
    )?;
    let stage = Regex::new(
        r"^ {0,3}(?:[-*+][ \t]+)?[*_]*([0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2})(?:[ \t:*_]|$)",
    )?;
    let log = Regex::new(r"^- ([0-9]{4}-[0-9]{2}-[0-9]{2}(?: [0-9]{2}:[0-9]{2})?)(?:\s|:|$)")?;
    let mut page = Page::default();
    let mut current = String::new();
    let mut seen = false;
    for line in text.lines() {
        if let Some(h) = heading.captures(line) {
            current = section
                .find(&h[2].to_lowercase())
                .filter(|_| &h[1] == "##")
                .map_or_default(|m| m.as_str().to_owned());
            page.plan |= current == "the plan";
            continue;
        }
        match current.as_str() {
            "current stage" if !seen && !line.trim().is_empty() => {
                seen = true;
                page.stage = stamp(&stage, line);
            }
            "log" => page.latest = page.latest.max(stamp(&log, line)),
            "the plan" => page.marked |= active.is_match(line),
            _ => {}
        }
    }
    Ok(page)
}

pub(crate) fn validate(text: &str, since: DateTime) -> Result<(), String> {
    let page = parse(text).map_err(|e| e.to_string())?;
    let stage = page
        .stage
        .ok_or("Current stage must start with a YYYY-MM-DD HH:MM timestamp")?;
    let minute = since.date().at(since.hour(), since.minute(), 0, 0);
    if stage < minute {
        return Err(format!(
            "Current stage is older than the session start minute at {}",
            minute.strftime("%Y-%m-%d %H:%M")
        ));
    }
    if Some(stage) < page.latest {
        return Err("Current stage is older than the newest Log entry".into());
    }
    if !page.plan {
        return Err("is missing the '## The plan' section".into());
    }
    if !page.marked {
        return Err("'## The plan' must mark a numbered step with <- WE ARE HERE".into());
    }
    Ok(())
}

#[test]
fn marked_steps_and_freshness() {
    let since = jiff::civil::date(2026, 12, 21).at(11, 12, 59, 0);
    let base = "## Current stage\n- **2026-12-21 11:12**\n## THE PLAN (rollout)\n";
    for step in [
        "5b. Build **<- WE ARE HERE**",
        "| 7c | plan | <- WE ARE HERE |",
    ] {
        let page = format!("{base}{step}");
        assert_eq!(validate(&page, since), Ok(()));
        assert!(validate(&format!("{page}\n## Log\n- 2026-12-21 11:13"), since).is_err());
    }
    assert!(validate(&format!("{base}mention <- WE ARE HERE"), since).is_err());
    assert!(!filled("**Big picture changes since last handoff:**"));
}

#[test]
fn handoff_template() {
    assert!(filled("- **Big picture changes since last handoff:** none"));
    assert!(filled("- **Big picture changes since last handoff**: none"));
    let template = include_str!("../../../skills/architect/references/handoff.md");
    assert!(!filled(template));
    assert!(filled(&template.replace(
        "<what changed in `initiative_<initiative>.md`, or none>",
        "none"
    )));
}
