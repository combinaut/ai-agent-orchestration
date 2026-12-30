use super::*;
mod ownership;
use crate::domain::agents::Groups;

const LEGACY: &str = include_str!("../../../../../tests/fixtures/sidebar-legacy.toml");
fn refresh(old: &str, theme: &str, palette: &str) -> String {
    let mut groups = Groups::default();
    groups.options.insert("theme".into(), theme.into());
    groups.options.insert("palette".into(), palette.into());
    let options = Options::new(&groups, "Text");
    let result = render(old, &options).unwrap();
    assert_eq!(result, render(&result, &options).unwrap());
    result
}

fn pick(old: &str) -> String {
    let header = if old.contains("[theme.custom.dark]") {
        "[theme.custom.dark]"
    } else {
        "[ui.sidebar.agents]"
    };
    old.replace("auto_switch = true", "auto_switch = false")
        .replace(header, &format!("name = \"nord\"\n{header}"))
}

#[test]
fn menu_pick_crosses_block_boundary() {
    for old in [
        LEGACY.to_owned(),
        refresh("", "System", "Plum"),
        refresh("", "System", "Herdr"),
    ] {
        let result = refresh(&pick(&old), "Light", "Slate");
        assert!(result.contains("[theme]\nauto_switch = false\nname = \"nord\"\n"));
        assert!(!result.contains("theme.custom"));
        assert_eq!(result, refresh(&result, "Dark", "Herdr"));
    }
}

#[test]
fn manual_pick_keeps_matching_name() {
    for (palette, header) in [("Plum", "[theme.custom]"), ("Herdr", "[ui.sidebar.agents]")] {
        let old = refresh("", "Dark", palette);
        let picked = old.replace(header, &format!("auto_switch = false\n{header}"));
        let result = refresh(&picked, "System", "Slate");
        assert!(result.contains("[theme]\nname = \"gruvbox\"\nauto_switch = false\n"));
        assert!(!result.contains("theme.custom"));
    }
}

#[test]
fn replacement_matches_another_default() {
    let old = refresh("", "Light", "Slate");
    let result = refresh(&old.replace("gruvbox-light", "gruvbox"), "System", "Plum");
    assert!(result.contains("[theme]\nname = \"gruvbox\"\n"));
}

#[test]
fn added_theme_fields_are_personal() {
    let old = refresh("", "System", "Herdr");
    for field in [
        "light_name = 'one-light'",
        "dark_name = 'dracula'",
        "name = 'nord'",
    ] {
        let result = refresh(
            &old.replace(
                "auto_switch = true",
                &format!("auto_switch = true\n{field}"),
            ),
            "Dark",
            "Plum",
        );
        assert!(result.contains(&format!("[theme]\n{field}\n")));
        assert!(!result.contains("sidebar_bg"));
    }
}

#[test]
fn edited_colour_survives_without_generated_colours() {
    let old = pick(LEGACY).replace("#291b47", "#123456");
    let result = refresh(&old, "Light", "Slate");
    assert!(result.contains("[theme.custom.dark]\nsidebar_bg = \"#123456\""));
    assert!(!result.contains("active_row_bg"));
    assert!(!result.contains("overlay0"));
    assert!(!result.contains("theme.custom.light"));
}

#[test]
fn untouched_legacy_defaults_follow_settings() {
    let result = refresh(LEGACY, "Dark", "Slate");
    assert_eq!(result, refresh("", "Dark", "Slate"));
    assert_eq!(
        refresh(&result, "Light", "Herdr"),
        refresh("", "Light", "Herdr")
    );
}

#[test]
fn edited_rows_keep_other_defaults_managed() {
    let old = refresh("", "System", "Plum");
    let result = refresh(&old.replace("row_gap = 0", "row_gap = 2"), "Light", "Herdr");
    assert!(result.contains("row_gap = 2"));
    assert!(result.contains("$side_group"));
    let removed = strip(result, "rows").unwrap();
    assert!(removed.contains("[ui.sidebar.agents]\nrow_gap = 2"));
    assert!(!removed.contains("$side_group"));
    assert!(!removed.contains("ui.sidebar.spaces"));
}

#[test]
fn edited_tabs_are_personal() {
    let old = LEGACY.replace("interval_seconds = 3", "interval_seconds = 9");
    let result = refresh(&old, "Dark", "Slate");
    assert!(result.contains("interval_seconds = 9"));
    assert!(!result.contains("combinaut.agents tabs"));
}

#[test]
fn added_tab_setting_keeps_command_managed() {
    let old = LEGACY.replace("tab_bar_right =", "sidebar_width = 40\ntab_bar_right =");
    let result = refresh(&old, "System", "Plum");
    assert!(result.contains("sidebar_width = 40"));
    assert!(result.contains(TABS));
    let removed = strip(result, "tabs").unwrap();
    assert!(removed.contains("sidebar_width = 40"));
    assert!(!removed.contains(TABS));
}

#[test]
fn crlf_pick_keeps_line_endings() {
    let result = refresh(&pick(LEGACY).replace('\n', "\r\n"), "Dark", "Slate");
    assert!(result.contains("name = \"nord\"\r\n"));
    assert!(!result.replace("\r\n", "").contains('\n'));
}

#[test]
fn edited_palette_keeps_other_colours_managed() {
    let old = refresh("", "System", "Plum").replace("#291b47", "#123456");
    let result = refresh(&old, "System", "Slate");
    assert!(result.contains("#123456"));
    assert!(result.contains("#354569"));
    let removed = strip(result, "palette").unwrap();
    assert!(removed.contains("#123456"));
    assert!(!removed.contains("#354569"));
}

#[test]
fn changed_name_inside_legacy_theme_is_personal() {
    let result = refresh(
        &LEGACY.replace("auto_switch = true", "name = \"nord\""),
        "Dark",
        "Slate",
    );
    assert!(result.contains("[theme]\nname = \"nord\"\n"));
    assert!(!result.contains("sidebar_bg"));
}

#[test]
fn old_fingerprints_recognize_changed_defaults() {
    let old = block("theme", "name = \"old-default\"").unwrap();
    let result = refresh(&format!("[theme]\n{old}"), "Dark", "Slate");
    assert!(result.contains("name = \"gruvbox\""));
    assert!(!result.contains("old-default"));
}

#[test]
fn added_value_before_record_keeps_its_ownership() {
    let old = refresh("", "System", "Plum");
    let result = refresh(
        &old.replace(
            "# >>> combinaut.agents theme\n",
            "# >>> combinaut.agents theme\nname = \"gruvbox\"\n",
        ),
        "Light",
        "Slate",
    );
    assert!(result.contains("[theme]\nname = \"gruvbox\"\n"));
    assert!(!result.contains("sidebar_bg"));
}

#[test]
fn legacy_palette_change_to_another_default_is_personal() {
    let old = LEGACY.replace("#291b47", "#172032");
    let result = refresh(&old, "System", "Plum");
    assert!(result.contains("#172032"));
}

#[test]
fn added_row_option_stays_personal() {
    let old = refresh("", "System", "Plum");
    let result = refresh(
        &old.replace("row_gap = 0", "row_gap = 0\nextra = 7"),
        "Light",
        "Herdr",
    );
    let removed = strip(result, "rows").unwrap();
    assert!(removed.contains("extra = 7"));
    assert!(!removed.contains("row_gap"));
}
