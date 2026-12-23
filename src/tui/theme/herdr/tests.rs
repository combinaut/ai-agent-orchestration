use super::*;

#[test]
fn theme_accent_uses_current_mode_and_overrides() {
    let config = toml::from_str(
        r#"
        [theme]
        name = "gruvbox"
        auto_switch = true
        light_name = "gruvbox-light"
        [theme.custom.dark]
        accent = "rgb(180, 21, 35)"
    "#,
    )
    .unwrap();
    assert_eq!(
        configured(Some(&config), None).accent,
        Color::Rgb(215, 153, 33)
    );
    assert_eq!(
        configured(Some(&config), Some("light")).accent,
        Color::Rgb(7, 102, 120)
    );
    assert_eq!(
        configured(Some(&config), Some("dark")).accent,
        Color::Rgb(180, 21, 35)
    );
}

#[test]
fn panel_background_uses_the_selected_theme_and_mode_override() {
    let config = toml::from_str(
        r##"
        [theme]
        name = "tokyo-night"
        auto_switch = true
        [theme.custom.dark]
        panel_bg = "#246"
        "##,
    )
    .unwrap();
    assert_eq!(
        configured(Some(&config), None).panel_bg,
        Some(Color::Rgb(26, 27, 38))
    );
    assert_eq!(
        configured(Some(&config), Some("light")).panel_bg,
        Some(Color::Rgb(239, 241, 245))
    );
    assert_eq!(
        configured(Some(&config), Some("dark")).panel_bg,
        Some(Color::Rgb(34, 68, 102))
    );
}

#[test]
fn reset_and_unknown_panel_backgrounds_leave_the_terminal_default() {
    for color in ["reset", "transparent", "invalid", "23", "brightblue"] {
        let config = toml::from_str(&format!(
            "[theme.custom]\npanel_bg = 'rgb(30, 40, 50)'\n[theme.custom.light]\npanel_bg = '{color}'"
        ))
        .unwrap();
        assert_eq!(
            configured(Some(&config), None).panel_bg,
            Some(Color::Rgb(30, 40, 50))
        );
        let mut config = config;
        config
            .get_mut("theme")
            .unwrap()
            .as_table_mut()
            .unwrap()
            .insert("auto_switch".into(), Value::Boolean(true));
        assert_eq!(configured(Some(&config), Some("light")).panel_bg, None);
    }
}

#[test]
fn button_background_uses_the_herdr_surface_for_each_mode() {
    let config = toml::from_str(
        r##"
        [theme]
        name = "tokyo-night"
        auto_switch = true
        light_name = "catppuccin-latte"
        [theme.custom.dark]
        surface0 = "#123456"
        "##,
    )
    .unwrap();
    assert_eq!(
        configured(Some(&config), None).surface0,
        Color::Rgb(36, 40, 59)
    );
    assert_eq!(
        configured(Some(&config), Some("light")).surface0,
        Color::Rgb(204, 208, 218)
    );
    assert_eq!(
        configured(Some(&config), Some("dark")).surface0,
        Color::Rgb(18, 52, 86)
    );
}
