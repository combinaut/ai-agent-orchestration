use jiff::{Timestamp, ToSpan, tz::TimeZone};
use std::collections::HashMap;
#[derive(Default)]
struct Session<'a> {
    label: &'a str,
    cost: Option<f64>,
    model: &'a str,
    date: &'a str,
}

fn price(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|x| x.is_finite())
}

#[derive(Default)]
struct Total {
    count: usize,
    cost: f64,
    missing: usize,
}

fn sessions(text: &str) -> Vec<Session<'_>> {
    let mut lines = text.split(['\r', '\n']).filter(|s| !s.is_empty());
    let header: Vec<_> = lines.next().unwrap_or_default().split('\t').collect();
    let index = |key| header.iter().rposition(|k| *k == key).unwrap_or(usize::MAX);
    let (id, date, label, cost) = (
        index("session_id"),
        index("closed_at"),
        index("workspace_label"),
        index("cost_usd"),
    );
    let model = index("model");
    let mut last = HashMap::new();
    let mut rows = Vec::new();
    for line in lines {
        let cells: Vec<_> = line.split('\t').collect();
        let field = |i: usize| cells.get(i).copied().unwrap_or_default();
        if field(id).is_empty() || field(date) == "closed_at" {
            continue;
        }
        let slot = *last.entry(field(id)).or_insert_with(|| {
            rows.push(Session::default());
            rows.len() - 1
        });
        rows[slot] = Session {
            label: field(label),
            cost: price(field(cost)),
            date: field(date),
            model: field(model),
        };
    }
    rows
}

fn valid(text: &str) -> bool {
    !text
        .split(['\t', '\r', '\n'])
        .any(|s| s.chars().count() > 131_072)
}

fn totals<'a>(
    sessions: impl Iterator<Item = Session<'a>>,
    unknown: &'a str,
) -> Vec<(&'a str, Total)> {
    let mut totals = HashMap::<_, Total>::new();
    for Session {
        label: name, cost, ..
    } in sessions
    {
        let total = totals
            .entry(if name.is_empty() { unknown } else { name })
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
    if !valid(text) {
        return "ledger: unreadable".into();
    }
    let sorted = totals(sessions(text).into_iter(), "-");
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
#[derive(Debug)]
pub struct Cost {
    /// Workspace label.
    pub workspace: String,
    /// Sum of recorded charges in USD.
    pub amount: Option<f64>,
    /// Sessions with no usable cost.
    pub missing: usize,
}

pub(super) fn weekly(text: &str, now: Timestamp, tz: TimeZone) -> Option<Vec<Cost>> {
    if !valid(text) {
        return None;
    }
    let date = tz.to_datetime(now).date();
    let start = date
        .checked_sub(date.weekday().to_monday_zero_offset().days())
        .ok()?
        .to_zoned_datetime(tz)
        .ok()?
        .timestamp();
    let rows = sessions(text).into_iter().filter(|s| {
        s.model.starts_with("claude-")
            && s.date
                .parse::<Timestamp>()
                .is_ok_and(|t| (start..=now).contains(&t))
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
