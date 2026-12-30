use super::{devices::Listed, log::Glance};
use crate::domain::remote::{DeviceId, DeviceName};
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

fn signed_in(title: &str, signed: &Signed<'_>, content: &Html) -> Html {
    let content = html! {
        nav { a href="/" { "Start" } " " a href="/devices" { "Devices" } " " a href="/log" { "Log" } }
        (content)
        button id="signout" { "Sign out" }
    };
    page(title, signed.csrf, Some(signed.left), &content)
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

pub(super) fn start(signed: &Signed<'_>, name: &DeviceName) -> Html {
    let content = html! { p { "Signed in as " (name.as_str()) } };
    signed_in("Start", signed, &content)
}

pub(super) fn devices(signed: &Signed<'_>, devices: &[Listed], own: DeviceId) -> Html {
    let content = html! {
        ul {
            @for device in devices {
                li {
                    (device.name.as_str())
                    @if device.id == own { " (this device)" }
                    ", paired " (device.paired.to_string())
                }
            }
        }
        p { "To lock one out, run on the Mac: orch remote lock-out NAME" }
    };
    signed_in("Devices", signed, &content)
}

fn named(id: &str, devices: &[Listed]) -> String {
    let device = devices.iter().find(|one| one.id.uuid().to_string() == id);
    device.map_or("a removed device".into(), |one| one.name.as_str().into())
}

fn entries(glance: &Glance, devices: &[Listed]) -> Html {
    html! {
        p { "The log is " (glance.percent) "% full. Newest first, times in UTC." }
        ul {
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
            p { "The log cannot be read, so nobody can sign in. On the Mac, run orch remote off, move the log away and start again." }
        }
    };
    signed_in("Log", signed, &content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external::remote::{clock, log::Entry};

    const SIGNED: Signed<'_> = Signed {
        csrf: "token",
        left: Duration::from_secs(9),
    };

    fn device(seed: u8, name: &str) -> Listed {
        Listed {
            name: name.parse().unwrap(),
            id: DeviceId::from_random([seed; 16]),
            paired: clock::utc(0).date(),
        }
    }

    #[test]
    fn names_are_shown_as_text() {
        let device = device(1, "<b>\"me\"</b>");
        for page in [
            start(&SIGNED, &device.name),
            devices(&SIGNED, &[device], DeviceId::from_random([2; 16])),
        ] {
            let page = page.into_string();
            assert!(page.contains("&lt;b&gt;&quot;me&quot;&lt;/b&gt;"), "{page}");
            assert!(!page.contains("<b>"));
            assert!(!page.contains("this device"));
        }
    }

    #[test]
    fn log_entries_name_their_device() {
        let device = device(1, "iPhone");
        let entry = |id: Option<String>| Entry {
            time: clock::utc(3900),
            event: "signed in".into(),
            device: id,
        };
        let known = device.id.uuid().to_string();
        let glance = Glance {
            entries: vec![entry(Some(known)), entry(Some("gone".into())), entry(None)],
            percent: 7,
        };
        let page = log(&SIGNED, Some(&glance), &[device]).into_string();
        for text in [
            "7% full",
            "<li>1970-01-01 01:05 signed in, iPhone</li>",
            "signed in, a removed device</li>",
            "signed in</li>",
        ] {
            assert!(page.contains(text), "{text}: {page}");
        }
    }
}
