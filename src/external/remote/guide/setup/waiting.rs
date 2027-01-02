use super::{Instant, POLL, Problem, Step, Ui, io};
use crate::{
    external::remote::tailscale::control::{browser, sign_in},
    tui::remote::{DNS, MAC, scan},
};
use crossterm::event::KeyCode as Key;
const IOS: &str = "https://tailscale.com/download/ios";
pub(in crate::external::remote::guide) fn phone(ui: &mut Ui, login: &str) -> io::Result<Key> {
    let (w, h) = ui.qr_size()?;
    let qr = scan(IOS, w, h);
    let action = if qr == IOS {
        "On your device, open this link in Safari."
    } else {
        "On your device, open Camera and scan this code."
    };
    let ready = super::super::panel::check(ui, super::status)?;
    let hint = match ready {
        Ok(super::Status::Ready(id)) if id.phone => "",
        _ => "\nCheck that your device is connected to Tailscale.",
    };
    let body = format!(
        "{action}\n{qr}\nInstall Tailscale and sign in as {login}.\nAllow the VPN and switch Tailscale on.{hint}\nOnce connected, press Enter on this Mac."
    );
    loop {
        ui.draw(
            "2 of 3 · Tailscale on your device",
            &body,
            "Already there? Enter   Tab back   Esc cancel",
        )?;
        match ui.read_key()? {
            Some(key @ (Key::Enter | Key::Tab | Key::Esc)) => return Ok(key),
            Some(Key::Char('q')) => return Err(io::ErrorKind::Interrupted.into()),
            _ => {}
        }
    }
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
