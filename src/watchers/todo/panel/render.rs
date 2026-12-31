use super::{Labels, State, data_time};

fn age(seconds: i64) -> String {
    match seconds {
        ..60 => "now".into(),
        60..3600 => format!("{}m", seconds / 60),
        3600..86400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86400),
    }
}

pub(super) fn lines(
    saved: &crate::domain::todo::State,
    state: &State,
    now: i64,
    labels: &Labels,
) -> Vec<String> {
    let mut lines = vec![];
    let mut previous = "";
    for item in saved.items.values() {
        let source = &item.source;
        let key = &item.id;
        if !saved.presence.visible_wait(source, &item.text)
            || !saved.review.visible(key)
            || saved.dismissed.contains(key)
            || saved.parked_sources.contains(source)
        {
            continue;
        }
        if source != previous {
            lines.push(format!("\n{}", labels.heading(source)));
            previous = source;
        }
        let age = age(now - data_time(state, key));
        lines.push(format!("- [{age}] {}", item.text));
    }
    lines
}
