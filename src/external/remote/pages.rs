pub(super) mod agents;
pub(super) mod machine;
pub(super) mod prs;
pub(super) mod safety;
pub(super) mod todo;

use maud::{DOCTYPE, Html, html};
use std::time::Duration;

/// What every page of a signed-in browser needs.
pub(super) struct Signed<'a> {
    pub(super) csrf: &'a str,
    pub(super) left: Duration,
}

fn page(title: &str, csrf: &str, content: &Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                meta name="csrf" content=(csrf);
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

fn badge_text(count: usize) -> String {
    if count > 99 {
        "99+".into()
    } else {
        count.to_string()
    }
}

fn nav_tab(active: &str, href: &str, label: &str, icon: &Html, badge: Option<&Html>) -> Html {
    html! {
        a href=(href) aria-current=[(active == href).then_some("page")] {
            svg class="ic" viewBox="0 0 24 24" aria-hidden="true" { (icon) }
            (label)
            @if let Some(extra) = badge { (extra) }
        }
    }
}

pub(super) fn nav_html(active: &str, todo_count: usize) -> Html {
    let badge = html! { i id="todo-badge" hidden[todo_count == 0] { (badge_text(todo_count)) } };
    html! {
        nav aria-label="Screens" {
            (nav_tab(active, "/todo", "To do", &html! {
                path d="M3 6l2 2 3-4M3 13l2 2 3-4M3 20l2 2 3-4M12 6h9M12 13h9M12 20h9" {}
            }, Some(&badge)))
            (nav_tab(active, "/agents", "Agents", &html! {
                circle cx="8" cy="8" r="4" {}
                circle cx="17" cy="10" r="3" {}
                path d="M1 21c0-9 14-9 14 0M17 16c4 0 6 2 6 5" {}
            }, None))
            (nav_tab(active, "/prs", "PRs", &html! {
                circle cx="6" cy="6" r="2.5" {}
                circle cx="6" cy="18" r="2.5" {}
                circle cx="18" cy="18" r="2.5" {}
                path d="M6 8.5v7M13 6h3a2 2 0 0 1 2 2v7.5M15 4l-2 2 2 2" {}
            }, None))
            (nav_tab(active, "/machine", "Machine", &html! {
                rect x="4" y="4" width="16" height="16" rx="2" {}
                rect x="9" y="9" width="6" height="6" {}
                path d="M9 1v3M15 1v3M9 20v3M15 20v3M1 9h3M1 15h3M20 9h3M20 15h3" {}
            }, None))
            (nav_tab(active, "/safety", "Safety", &html! {
                path d="M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4" {}
            }, None))
        }
    }
}

pub(super) fn split_page(
    title: &str,
    active: &str,
    signed: &Signed<'_>,
    todo_count: usize,
    body: &Html,
    detail: &Html,
) -> Html {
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
                div id="app" {
                    div id="l" {
                        main id="m" {
                            p class="banner" id="stream-note" role="status" {}
                            (body)
                        }
                        (nav_html(active, todo_count))
                    }
                    div id="r" {
                        (detail)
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
    page("Sign in", csrf, &content)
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
    page("Pair this device", csrf, &content)
}

#[cfg(test)]
mod tests;

fn failures(rows: &[(&str, u64)]) -> Html {
    html! {
        @for (name, since) in rows {
            p class="banner" role="alert" { (name) " unavailable since " (agents::time_tag(*since)) }
        }
    }
}

fn empty_title(
    total: usize,
    live: bool,
    clear: &'static str,
    unknown: &'static str,
) -> Option<&'static str> {
    (total == 0).then_some(if live { clear } else { unknown })
}
