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
                            (row.pace_text)
                            @if let Some(ts) = row.reset_utc {
                                " · Resets " (time_tag(ts))
                            }
                        }
                        @if let Some(ts) = row.avoided_until_utc {
                            p class="s" { "Avoiding until " (time_tag(ts)) }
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
            @match health {
                WatcherHealth::Unavailable => {
                    p class="tag" { span { "No watcher readings yet." } }
                }
                WatcherHealth::Fresh if stale => {
                    p class="tag" { span { "Last known fresh" } }
                }
                WatcherHealth::Fresh => {
                    p class="tag" { i class="g" aria-hidden="true" {} span { "All fresh" } }
                }
                WatcherHealth::Disabled => {
                    p class="tag" { i aria-hidden="true" {} span { "Watchers disabled" } }
                }
                WatcherHealth::Stale(names) => {
                    p class="tag" {
                        i class="o" aria-hidden="true" {}
                        span {
                            @if names.is_empty() { "Some watchers stale" }
                            @else { "Stale: " (names.join(", ")) }
                        }
                    }
                    p class="s" { "Run orch doctor on the Mac." }
                }
            }
        }
    }
}
