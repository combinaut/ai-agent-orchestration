use ratatui::style::{Color, Modifier, Style};

pub(super) const ACTIVE: Style = Style::new()
    .bg(Color::Indexed(141))
    .fg(Color::Black)
    .add_modifier(Modifier::BOLD);
pub(super) const SELECTED: Style = Style::new()
    .bg(Color::Indexed(60))
    .fg(Color::White)
    .add_modifier(Modifier::BOLD);
pub(super) const FOOTER: Style = Style::new().bg(Color::Indexed(236)).fg(Color::White);
pub(super) fn clean(text: &str) -> String {
    text.replace(char::is_control, "�")
}
