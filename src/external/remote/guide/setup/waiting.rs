use super::{Instant, POLL, Problem, Step, Ui, io};
use crate::{
    external::remote::tailscale::control::{browser, sign_in},
    tui::remote::{DNS, MAC, scan},
};
const IOS: &str = "https://tailscale.com/download/ios";
pub(super) fn phone(ui: &mut Ui, login: &str, again: bool) -> io::Result<()> {
    let (w, h) = ui.qr_size()?;
    let qr = scan(IOS, w, h);
    let action = if qr == IOS {
        "Open this address on your device."
    } else {
        "Scan this with the camera."
    };
    let hint = if again {
        Problem::Phone.text()
    } else {
        "Waiting for your device…".into()
    };
    let body = format!(
        "✔ Tailscale on this Mac\n✔ Signed in as {login}\n● Tailscale on your device\n{action} Install the app, same account.\n{qr}\n{hint}"
    );
    ui.draw("Connect your device to orch", &body, "Esc quit")?;
    ui.wait(Instant::now() + POLL).map(drop)
}

pub(super) fn login(ui: &mut Ui, again: bool) -> io::Result<()> {
    ui.draw(
        "Sign in on this Mac",
        "Finish signing in to Tailscale in your browser.",
        "r try again   Esc quit",
    )?;
    if !again || ui.wait(Instant::now() + POLL)? == Some('r') {
        ui.confirm(
            "Sign in on this Mac",
            "Open Tailscale sign-in?",
            "Yes, sign in",
        )?;
        ui.draw(
            "Sign in on this Mac",
            "Finish signing in to Tailscale in your browser.",
            "Esc quit",
        )?;
        if let Err(error) = super::super::panel::check(ui, sign_in)? {
            ui.retry(&error.to_string())?;
        }
    }
    Ok(())
}

pub(super) fn page(ui: &mut Ui, step: Step, again: bool) -> io::Result<()> {
    let (title, url, text) = if step == Step::Install {
        (
            "Tailscale on this Mac",
            MAC,
            concat!("Install Tailscale and allow the VPN extension. Open the app.\n",
                "Already installed? In Settings → CLI integration → Show me how, select Install Now.\n",
                "App Store version: put Tailscale in Applications and reopen it.").into(),
        )
    } else if again {
        ("Turn on HTTPS on this Mac", DNS, Problem::Https.text())
    } else {
        (
            "Turn on HTTPS on this Mac",
            DNS,
            "● HTTPS is off in your network\nScroll to HTTPS Certificates and click Enable HTTPS."
                .into(),
        )
    };
    let body = format!("{text}\n{url}\nWaiting…");
    ui.draw(title, &body, "o open the page again   Esc quit")?;
    if !again {
        let _ = super::super::panel::check(ui, move || browser(url))?;
    }
    if ui.wait(Instant::now() + POLL)? == Some('o') {
        super::super::panel::check(ui, move || browser(url))??;
    }
    Ok(())
}
