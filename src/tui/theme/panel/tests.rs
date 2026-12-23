use super::*;

#[test]
fn light_and_dark_surfaces_keep_text_and_swatch_contrast() {
    for bg in [Color::Rgb(24, 24, 37), Color::Rgb(239, 241, 245)] {
        let surface = Surface::new(bg);
        let mut hint = Cell::default();
        hint.set_symbol("h")
            .set_style(ratatui::style::Style::new().add_modifier(Modifier::DIM));
        surface.paint(&mut hint);
        assert_eq!(hint.bg, bg);
        assert!(readable(hint.fg, surface.brightness).is_some());
        assert!(!hint.modifier.contains(Modifier::DIM));

        let mut swatch = Cell::default();
        swatch.set_symbol("▆").set_fg(bg);
        surface.paint(&mut swatch);
        assert_eq!(swatch.fg, bg);
        assert!(readable(swatch.fg, luminance(swatch.bg).unwrap()).is_some());

        let mut selection = Cell::default();
        selection.set_symbol("r").set_bg(bg).set_fg(bg);
        surface.paint(&mut selection);
        assert_eq!(selection.bg, bg);
        assert!(readable(selection.fg, surface.brightness).is_some());
    }
}
