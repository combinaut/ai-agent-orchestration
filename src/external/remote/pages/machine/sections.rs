use super::{HostMetric, Html, UsageRow, WatcherHealth, bar_html, html, time_tag};
pub(super) fn usage_section(rows: &[UsageRow], stale: bool) -> Html {
    let class = if stale { "list stale-card" } else { "list" };
    html! {
        h3 { "AI usage" }
        @if rows.is_empty() {
            article class="card" {
                p class="s" { "No providers enabled." }
            }
        } @else {
            ul class=(class) {
                @for row in rows {
                    li data-id=(row.id) {
                        div class="mrow" {
                            b { (row.provider) " · " (row.window_label) }
                            span class="s" { (row.value_text) }
                        }
                        (bar_html(row.bar))
                        p class="s" {
                            (usage_text(row))
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn host_section(
    metrics: &[HostMetric],
    slots: &[String],
    slots_omitted: usize,
    stale: bool,
) -> Html {
    let class = if stale { "list stale-card" } else { "list" };
    html! {
        h3 { "This Mac" }
        ul class=(class) {
            @for metric in metrics {
                li data-id=(metric.id) {
                    div class="mrow" {
                        b { (metric.label) }
                        span class="s" { (metric.value_text) }
                    }
                    (bar_html(metric.bar))
                    @if !metric.detail_text.is_empty() {
                        p class="s" { (metric.detail_text) }
                    }
                }
            }
        }
        @if !slots.is_empty() {
            p class="hint" {
                "Running: " (slots.join(", "))
                @if slots_omitted > 0 { " · +" (slots_omitted) " more" }
            }
        }
    }
}

pub(super) fn watcher_section(health: &WatcherHealth, stale: bool) -> Html {
    let class = if stale { "card stale-card" } else { "card" };
    html! {
        h3 { "Background watchers" }
        article class=(class) {
            p class="tag" {
                @match health {
                    WatcherHealth::Fresh if !stale => { i class="g" aria-hidden="true" {} }
                    WatcherHealth::Disabled => { i aria-hidden="true" {} }
                    WatcherHealth::Stale(_) => { i class="o" aria-hidden="true" {} }
                    WatcherHealth::Fresh | WatcherHealth::Unavailable => {}
                }
                span { (watcher_text(health, stale)) }
            }
            @if matches!(health, WatcherHealth::Stale(_)) {
                p class="s" { "Run orch doctor on the Mac." }
            }
        }
    }
}

pub(super) fn usage_text(row: &UsageRow) -> Html {
    html! {
        (row.pace_text)
        @if let Some(ts) = row.reset_utc { " · Resets " (time_tag(ts)) }
        @if let Some(ts) = row.avoided_until_utc { " · Avoiding until " (time_tag(ts)) }
    }
}

pub(super) fn watcher_text(health: &WatcherHealth, stale: bool) -> String {
    match health {
        WatcherHealth::Unavailable => "No watcher readings yet.".into(),
        WatcherHealth::Fresh if stale => "Last known fresh".into(),
        WatcherHealth::Fresh => "All fresh".into(),
        WatcherHealth::Disabled => "Watchers disabled".into(),
        WatcherHealth::Stale(names) if names.is_empty() => "Some watchers stale".into(),
        WatcherHealth::Stale(names) => format!("Stale: {}", names.join(", ")),
    }
}
