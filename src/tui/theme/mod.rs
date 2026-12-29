use ratatui::style::{Color, Modifier, Style};

mod herdr;
pub(super) use herdr::{apply_mode, initialize};
mod panel;
pub(super) use panel::paint_popup;

pub(super) const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
pub(super) const HINT: Style = Style::new().add_modifier(Modifier::DIM);
pub(super) const MUTED: Style = BOLD.add_modifier(Modifier::REVERSED);

pub(super) fn accent() -> Color {
    herdr::palette().map_or(Color::Blue, |palette| palette.accent)
}

pub(super) fn link() -> Style {
    Style::new().fg(accent()).add_modifier(Modifier::UNDERLINED)
}

pub(super) fn active() -> Style {
    let bg = accent();
    let fg = match bg {
        Color::Reset => return MUTED,
        Color::Rgb(r, g, b)
            if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 145_000 =>
        {
            Color::Black
        }
        Color::White | Color::Cyan | Color::Yellow | Color::LightCyan | Color::LightYellow => {
            Color::Black
        }
        _ => Color::White,
    };
    BOLD.bg(bg).fg(fg)
}

pub(super) fn button_style(primary: bool) -> Style {
    let background = if primary {
        accent()
    } else {
        herdr::palette().map_or(Color::Rgb(49, 50, 68), |palette| palette.surface0)
    };
    panel::ink_for(background).map_or(MUTED, |ink| BOLD.bg(background).fg(ink))
}

pub(super) fn clean(text: &str) -> String {
    text.replace(char::is_control, "�")
}
