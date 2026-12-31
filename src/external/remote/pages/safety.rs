use super::{Signed, split_page};
use crate::{
    domain::remote::DeviceId,
    external::remote::{
        devices::Listed,
        log::{Entry, Glance},
    },
};
use maud::{Html, html};
use time::OffsetDateTime;

const NEW_LOG: &str = "On the Mac, run orch remote off, move the log away and start again.";

fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(text.len());
    out.extend(first.to_uppercase());
    out.push_str(chars.as_str());
    out
}

fn device_label(device: &Listed) -> String {
    crate::domain::remote::agents::safe_name(device.name.as_str(), "Device", 64)
}

fn named(id: &str, devices: &[Listed]) -> String {
    let device = devices.iter().find(|one| one.id.uuid().to_string() == id);
    device.map_or_else(|| "A removed device".into(), device_label)
}

fn entry_time(dt: OffsetDateTime) -> Html {
    let iso = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
    );
    let shown = format!("{:02}:{:02}", dt.hour(), dt.minute());
    html! { time datetime=(iso) { (shown) } }
}

fn devices_section(devices: &[Listed], own: DeviceId) -> Html {
    html! {
        h3 { "Devices" }
        ul class="group" {
            @for device in devices {
                li {
                    div class="row" {
                        span {
                            b { (device_label(device)) }
                            small { "Paired " (device.paired.to_string()) }
                        }
                        span class="tag" {
                            @if device.id == own {
                                i class="g" aria-hidden="true" {}
                                span { "This device" }
                            } @else {
                                span { "Paired" }
                            }
                        }
                    }
                }
            }
        }
        p class="hint" {
            "To lock a device out, run on the Mac: "
            span class="code-hint" { "orch remote lock-out NAME" }
        }
    }
}

fn off_section() -> Html {
    html! {
        h3 { "Remote app" }
        ul class="group" {
            li {
                div class="row" {
                    span {
                        b { "Remote app is on" }
                        small { "Locks after 5 min idle · 15 min max" }
                    }
                    span class="tag" {
                        i class="g" aria-hidden="true" {}
                        span { "Running" }
                    }
                }
            }
        }
        p class="hint" {
            "To switch off from the Mac: "
            span class="code-hint" { "orch remote off" }
        }
        button type="button" class="btn-signout" id="signout" { "Sign out" }
    }
}

fn log_entry_row(entry: &Entry, devices: &[Listed]) -> Html {
    html! {
        li {
            div class="row" {
                span {
                    b { (capitalize_first(&entry.event)) }
                    @if let Some(id) = &entry.device {
                        small { (named(id, devices)) }
                    }
                }
                span class="tag" { (entry_time(entry.time)) }
            }
        }
    }
}

fn log_section(glance: Option<&Glance>, devices: &[Listed]) -> Html {
    html! {
        h3 { "Activity log" }
        @if let Some(glance) = glance {
            @if glance.full {
                p class="banner err" role="alert" {
                    "Sign-in and pairing are paused, because the log has no room. " (NEW_LOG)
                }
            }
            p class="sub-hint" { "The log is " (glance.percent) "% full. Newest first." }
            @if glance.entries.is_empty() {
                article class="card" { p class="s" { "No events recorded." } }
            } @else {
                ul class="group" {
                    @for entry in &glance.entries { (log_entry_row(entry, devices)) }
                }
            }
        } @else {
            p class="banner err" role="alert" {
                "The log cannot be read, so nobody can sign in. " (NEW_LOG)
            }
        }
    }
}

pub(crate) fn fragment(devices: &[Listed], own: DeviceId, glance: Option<&Glance>) -> Html {
    html! {
        div id="safety-root" {
            header {
                h1 { "Safety" }
                p { "Devices, session, and activity log · Captured " (super::agents::time_tag(crate::external::remote::clock::since_1970())) }
            }
            (devices_section(devices, own))
            (off_section())
            (log_section(glance, devices))
            p role="status" class="s" {}
        }
    }
}

pub(crate) fn detail_html(devices: &[Listed], glance: Option<&Glance>) -> Html {
    let space = glance.map_or_else(
        || "Unavailable".into(),
        |g| format!("{}% of 32 MiB used", g.percent),
    );
    html! {
        section id="d" aria-label="Safety overview" {
            div class="top b7" {
                h2 { "Safety overview" }
                p class="role" { "Read-only status and Mac commands" }
            }
            dl class="meta" {
                dt { "Session" }
                dd { "5 min idle · 15 min max" }
                dt { "Devices" }
                dd { (devices.len()) " paired (cap: 8)" }
                dt { "Log space" }
                dd { (space) }
                dt { "Lock out" }
                dd { span class="code-hint" { "orch remote lock-out NAME" } }
                dt { "Switch off" }
                dd { span class="code-hint" { "orch remote off" } }
            }
            p class="ro" { "Device lock-out and remote off from the phone arrive in part 4." }
        }
    }
}

pub(crate) fn page(
    signed: &Signed<'_>,
    devices: &[Listed],
    own: DeviceId,
    glance: Option<&Glance>,
    todo_count: usize,
) -> Html {
    let body = fragment(devices, own, glance);
    let detail = detail_html(devices, glance);
    split_page("Safety", "/safety", signed, todo_count, &body, &detail)
}

#[cfg(test)]
mod tests;
