pub(super) mod agents;
#[cfg(test)]
pub(super) mod safety;
#[cfg(test)]
pub(super) mod todo;

use super::{devices::Listed, log::Glance};
use crate::domain::remote::DeviceId;
use maud::{DOCTYPE, Html, html};
use std::time::Duration;

/// What every page of a signed-in browser needs.
pub(super) struct Signed<'a> {
    pub(super) csrf: &'a str,
    pub(super) left: Duration,
}

fn page(title: &str, csrf: &str, back: Option<Duration>, content: &Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                meta name="csrf" content=(csrf);
                @if let Some(left) = back {
                    meta http-equiv="refresh" content={ (left.as_secs() + 1) ";url=/" };
                }
                title { (title) " - orch" }
                script defer src="/app.js" {}
            }
            body {
                main {
                    h1 { (title) }
                    (content)
                    p role="status" {}
                }
            }
        }
    }
}

pub(super) fn nav_html(active: &str) -> Html {
    let current = |href: &str| (active == href).then_some("page");
    html! {
        nav aria-label="Screens" {
            a href="/agents" aria-current=[current("/agents")] {
                svg class="ic" viewBox="0 0 24 24" aria-hidden="true" {
                    circle cx="8" cy="8" r="4" {}
                    circle cx="17" cy="10" r="3" {}
                    path d="M1 21c0-9 14-9 14 0M17 16c4 0 6 2 6 5" {}
                }
                "Agents"
            }
            a href="/devices" aria-current=[current("/devices")] {
                svg class="ic" viewBox="0 0 24 24" aria-hidden="true" {
                    path d="M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4" {}
                }
                "Devices"
            }
            a href="/log" aria-current=[current("/log")] {
                svg class="ic" viewBox="0 0 24 24" aria-hidden="true" {
                    path d="M4 6h16M4 12h16M4 18h10" {}
                }
                "Log"
            }
        }
    }
}

fn signed_in(title: &str, active: &str, signed: &Signed<'_>, content: &Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                meta name="csrf" content=(signed.csrf);
                meta http-equiv="refresh" content={ (signed.left.as_secs() + 1) ";url=/" };
                title { (title) " - orch" }
                link rel="stylesheet" href="/app.css";
                script defer src="/app.js" {}
            }
            body {
                div id="app" class="single" {
                    div id="l" {
                        main id="m" {
                            header { h1 { (title) } }
                            (content)
                            button id="signout" class="btn" { "Sign out" }
                            p class="s" role="status" {}
                        }
                        (nav_html(active))
                    }
                }
            }
        }
    }
}

pub(super) fn sign_in(csrf: &str) -> Html {
    let content = html! {
        button id="login" { "Sign in" }
        p { a href="/pair" { "Pair this device" } }
    };
    page("Sign in", csrf, None, &content)
}

pub(super) fn pair(csrf: &str) -> Html {
    let content = html! {
        p { "Type the code that the Mac shows." }
        label {
            "Pairing code "
            input autocomplete="off" autocapitalize="characters" spellcheck="false" maxlength="16";
        }
        button id="pair" { "Create passkey" }
        p { a href="/" { "Sign in" } }
    };
    page("Pair this device", csrf, None, &content)
}

pub(super) fn devices(signed: &Signed<'_>, devices: &[Listed], own: DeviceId) -> Html {
    let content = html! {
        ul class="list" {
            @for device in devices {
                li {
                    (device.name.as_str())
                    @if device.id == own { " (this device)" }
                    ", paired " (device.paired.to_string())
                }
            }
        }
        p class="s" { "To lock one out, run on the Mac: orch remote lock-out NAME" }
    };
    signed_in("Devices", "/devices", signed, &content)
}

fn named(id: &str, devices: &[Listed]) -> String {
    let device = devices.iter().find(|one| one.id.uuid().to_string() == id);
    device.map_or("a removed device".into(), |one| one.name.as_str().into())
}

const NEW_LOG: &str = "On the Mac, run orch remote off, move the log away and start again.";

fn entries(glance: &Glance, devices: &[Listed]) -> Html {
    html! {
        p class="s" { "The log is " (glance.percent) "% full. Newest first, times in UTC." }
        @if glance.full {
            p class="banner" role="alert" { "Sign-in and pairing are paused, because the log has no room. " (NEW_LOG) }
        }
        ul class="list" {
            @for entry in &glance.entries {
                li {
                    (entry.time.date().to_string())
                    (format!(" {:02}:{:02} ", entry.time.hour(), entry.time.minute()))
                    (entry.event)
                    @if let Some(id) = &entry.device { ", " (named(id, devices)) }
                }
            }
        }
    }
}

pub(super) fn log(signed: &Signed<'_>, glance: Option<&Glance>, devices: &[Listed]) -> Html {
    let content = html! {
        @if let Some(glance) = glance {
            (entries(glance, devices))
        } @else {
            p class="banner" role="alert" { "The log cannot be read, so nobody can sign in. " (NEW_LOG) }
        }
    };
    signed_in("Log", "/log", signed, &content)
}

#[cfg(test)]
mod tests;
