mod ui;
use qrcode::{QrCode, render::unicode::Dense1x2};
pub(crate) use ui::Ui;

pub(crate) const STOP: &str = "Stop sharing? All devices are signed out.";
pub(crate) const MAC: &str = "https://tailscale.com/download/mac";
pub(crate) const DNS: &str = "https://console.tailscale.com/admin/dns";

pub(crate) fn allowed(url: &str) -> bool {
    matches!(url, MAC | DNS)
        || url
            .strip_prefix("https://login.tailscale.com/a/")
            .is_some_and(|token| {
                (1..=128).contains(&token.len())
                    && token
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
}

pub(crate) enum Problem<'a> {
    Phone,
    Port(u16),
    Replace(&'a str),
    Unknown,
    Login(&'a str),
    Https,
    Changed,
    Expired,
    Damaged(&'a str),
    Log(&'a str),
    Off,
}

impl Problem<'_> {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Phone => "Open Tailscale on your device, switch it on, then scan again.".into(),
            Self::Port(port) => format!("Another program uses port {port}. Close it, then press r to try again."),
            Self::Replace(url) => format!("This Mac already shares {url} at this address. orch can replace it and put it back when you switch off. Replace it?"),
            Self::Unknown => "This address is public or has a setup orch does not know. orch changes nothing. Check Tailscale Serve and try again.".into(),
            Self::Login(login) => format!("On the device you want to pair, sign in to Tailscale as {login}."),
            Self::Https => "HTTPS is still off. Click Enable HTTPS on the page in your browser.".into(),
            Self::Changed => "This Mac has a new name. Old pairings no longer work. Remove them and pair again?".into(),
            Self::Expired => "This code no longer works. Press n for a new one.".into(),
            Self::Damaged(path) => format!("orch cannot read {path}. Nobody can sign in. Move the file away and pair your devices again."),
            Self::Log(path) => format!("The log cannot be written, so sign-in is paused. Switch off, move {path} away, start again."),
            Self::Off => "The route is still open. Run: tailscale serve --https=443 off".into(),
        }
    }
}

fn symbol(url: &str) -> Option<String> {
    let qr = QrCode::new(url).ok()?;
    Some(
        qr.render::<Dense1x2>()
            .quiet_zone(true)
            .dark_color(Dense1x2::Dark)
            .light_color(Dense1x2::Light)
            .build(),
    )
}

pub(crate) fn scan(url: &str, width: u16, height: u16) -> String {
    if width == 0 {
        return url.into();
    }
    symbol(url)
        .filter(|qr| {
            qr.lines().count() + 10 <= usize::from(height)
                && qr
                    .lines()
                    .all(|line| line.chars().count() + 4 <= usize::from(width))
        })
        .unwrap_or_else(|| url.into())
}

pub(crate) const HOME_SCREEN: &str =
    "To keep orch handy, open it in Safari.\nTap Share, then Add to Home Screen.";

pub(crate) fn saved() -> String {
    format!("Passkey saved. Sign in on your device.\n{HOME_SCREEN}")
}

pub(crate) fn pair(url: &str, code: &str, width: u16, height: u16) -> String {
    let image = scan(url, width, height);
    if image == url {
        return format!(
            "1 On your device, open this link in Safari.\n{url}\n2 Enter this code and tap Create passkey.\n    {code}"
        );
    }
    format!(
        "1 On your device, open Camera and scan this code.\n{image}\n2 Tap the link, enter this code and tap Create passkey.\n    {code}"
    )
}

impl Ui {
    pub(crate) fn draw_scan(
        &mut self,
        title: &str,
        keys: &str,
        body: impl Fn(u16, u16) -> String,
    ) -> std::io::Result<()> {
        let (width, height) = self.qr_size()?;
        let mut text = body(width, height);
        if width > 0 && !layout(title, &text, keys, width.saturating_sub(4), height).1 {
            text = body(0, 0);
        }
        self.draw(title, &text, keys)
    }
}

#[cfg(test)]
mod tests;

use super::{setup::view::LOGO, theme};
use ratatui::{
    style::{Color, Stylize},
    text::{Line, Text},
};

fn row(line: &str) -> Line<'_> {
    let text = Line::from(line);
    if line.starts_with("› ") {
        return text.style(theme::active());
    }
    if line.len() > 8 && line.chars().all(|c| matches!(c, ' ' | '▀' | '▄' | '█')) {
        return text.fg(Color::Rgb(0, 0, 0)).bg(Color::Rgb(255, 255, 255));
    }
    text
}

fn layout<'a>(
    title: &'a str,
    body: &'a str,
    keys: &'a str,
    width: u16,
    height: u16,
) -> (Text<'a>, bool) {
    let mut lines = Vec::new();
    let used = body
        .lines()
        .map(|line| {
            line.chars()
                .count()
                .max(1)
                .div_ceil(usize::from(width.max(1)))
        })
        .sum::<usize>()
        + 4;
    let logo = LOGO.split("\n\n  one").next().unwrap_or_default();
    if width >= 56 && usize::from(height) > used + logo.lines().count() {
        lines.extend(logo.lines().map(|s| Line::from(s).bold()));
        lines.push(Line::default());
    }
    lines.push(Line::from(title).bold());
    lines.push(Line::default());
    lines.extend(body.lines().map(row));
    lines.push(Line::default());
    lines.push(Line::from(keys).style(theme::HINT));
    let text = Text::from(lines);
    let rows = ratatui::widgets::Paragraph::new(text.clone())
        .wrap(ratatui::widgets::Wrap { trim: false })
        .line_count(width);
    if width == 0 || rows > usize::from(height) {
        return (Text::from("Make the window bigger."), false);
    }
    (text, true)
}

pub(crate) mod panel;
