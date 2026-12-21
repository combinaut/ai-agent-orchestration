use std::collections::HashMap;

#[derive(Default)]
struct Total {
    count: usize,
    cost: f64,
    missing: usize,
}

fn sessions(text: &str) -> Vec<(&str, Option<f64>)> {
    let mut lines = text.split(['\r', '\n']).filter(|s| !s.is_empty());
    let header: Vec<_> = lines.next().unwrap_or_default().split('\t').collect();
    let index = |key| header.iter().rposition(|k| *k == key).unwrap_or(usize::MAX);
    let (id, date, label, cost) = (
        index("session_id"),
        index("closed_at"),
        index("workspace_label"),
        index("cost_usd"),
    );
    let mut last = HashMap::new();
    let mut rows = Vec::new();
    for line in lines {
        let cells: Vec<_> = line.split('\t').collect();
        let field = |i: usize| cells.get(i).copied().unwrap_or_default();
        if field(id).is_empty() || field(date) == "closed_at" {
            continue;
        }
        let slot = *last.entry(field(id)).or_insert_with(|| {
            rows.push(("", None));
            rows.len() - 1
        });
        let price = field(cost)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite());
        rows[slot] = (field(label), price);
    }
    rows
}

pub(crate) fn ledger(text: &str) -> String {
    if text
        .split(['\t', '\r', '\n'])
        .any(|s| s.chars().count() > 131_072)
    {
        return "ledger: unreadable".into();
    }
    let mut totals = HashMap::<_, Total>::new();
    for (name, cost) in sessions(text) {
        let total = totals
            .entry(if name.is_empty() { "-" } else { name })
            .or_default();
        total.count += 1;
        total.cost += cost.unwrap_or_default();
        total.missing += usize::from(cost.is_none());
    }
    if totals.is_empty() {
        return "ledger: no sessions yet".into();
    }
    let mut sorted: Vec<_> = totals.into_iter().collect();
    sorted.sort_by(|(a, x), (b, y)| y.cost.total_cmp(&x.cost).then(a.cmp(b)));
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
