mod records;

use super::window::timestamp;
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use records::{Session, sessions};
use std::collections::HashMap;

#[derive(Default)]
struct Total {
    count: usize,
    cost: f64,
    missing: usize,
}

fn totals<'a>(
    sessions: impl Iterator<Item = &'a Session>,
    unknown: &'a str,
) -> Vec<(&'a str, Total)> {
    let mut totals = HashMap::<_, Total>::new();
    for Session {
        label: name, cost, ..
    } in sessions
    {
        let total = totals
            .entry(if name.is_empty() {
                unknown
            } else {
                name.as_str()
            })
            .or_default();
        total.count += 1;
        total.cost += cost.unwrap_or_default();
        total.missing += usize::from(cost.is_none());
    }

    let mut sorted: Vec<_> = totals.into_iter().collect();
    sorted.sort_by(|(a, x), (b, y)| y.cost.total_cmp(&x.cost).then(a.cmp(b)));
    sorted
}

pub(crate) fn ledger(text: &str) -> String {
    let Some(sessions) = sessions(text) else {
        return "ledger: unreadable".into();
    };
    let sorted = totals(sessions.iter(), "-");
    if sorted.is_empty() {
        return "ledger: no sessions yet".into();
    }
    sorted.into_iter().map(row).collect::<Vec<_>>().join("\n")
}

fn row(
    (
        label,
        Total {
            count,
            cost,
            missing,
        },
    ): (&str, Total),
) -> String {
    let plural = if count == 1 { "" } else { "s" };
    let note = if missing == 0 {
        String::new()
    } else {
        format!(" ({missing} without cost)")
    };
    format!("{label}: {count} session{plural} ${cost:.2}{note}")
}

/// Closed Claude sessions grouped by workspace since local Monday.
#[derive(Debug, Clone)]
pub struct Cost {
    /// Workspace label.
    pub workspace: String,
    /// Sum of recorded charges in USD.
    pub amount: Option<f64>,
    /// Sessions with no usable cost.
    pub missing: usize,
}

pub(super) fn weekly(text: &str, now: Timestamp, tz: TimeZone) -> Option<Vec<Cost>> {
    let sessions = sessions(text)?;
    let date = tz.to_datetime(now).date();
    let start = date
        .checked_sub(date.weekday().to_monday_zero_offset().days())
        .ok()?
        .to_zoned_datetime(tz)
        .ok()?
        .timestamp();
    let rows = sessions.iter().filter(|s| {
        s.model.starts_with("claude-")
            && timestamp(&s.date).is_some_and(|t| (start..=now).contains(&t))
    });
    Some(
        totals(rows, "unknown")
            .into_iter()
            .map(|(name, total)| Cost {
                workspace: name.into(),
                amount: (total.missing < total.count).then_some(total.cost),
                missing: total.missing,
            })
            .collect(),
    )
}
