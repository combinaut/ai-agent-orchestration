use super::{parse, refresh, strip};

#[test]
fn refresh_keeps_external_theme_over_duplicate_managed_key() {
    for (old, user) in duplicates() {
        let result = refresh(&old, "Light", "Slate");
        assert_theme(&result, user);
        assert!(!result.contains("theme.custom"));
    }
}

#[test]
fn uninstall_keeps_external_theme_over_duplicate_managed_key() {
    for (old, user) in duplicates() {
        assert_theme(&strip(old, "theme").unwrap(), user);
    }
}

fn duplicates() -> impl Iterator<Item = (String, &'static str)> {
    [
        ("System", "auto_switch = false\nname = 'nord'"),
        ("Dark", "name = 'nord'"),
        ("Dark", "auto_switch = true"),
    ]
    .into_iter()
    .flat_map(|(theme, user)| {
        let recorded = refresh("", theme, "Plum");
        [recorded.clone(), without_records(&recorded)]
            .map(|text| (text.replace("[theme]", &format!("[theme]\n{user}")), user))
    })
}

fn assert_theme(text: &str, user: &str) {
    assert!(!text.contains("combinaut.agents theme"));
    let mut data = parse(text).unwrap();
    let theme = data.get_mut("theme").unwrap().as_table_mut().unwrap();
    theme.remove("custom");
    assert_eq!(*theme, parse(user).unwrap());
}

fn without_records(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| !line.starts_with("# orch values: "))
        .collect()
}

#[test]
fn palette_keeps_personal_theme_and_colour_together() {
    let old = "# >>> combinaut.agents palette\n[theme]\nname = 'nord'\n[theme.custom]\nsidebar_bg = '#123456'\n# <<< combinaut.agents palette\n";
    let expected = parse(old).unwrap();
    for theme in ["Dark", "Light", "System"] {
        let result = refresh(old, theme, "Slate");
        assert_eq!(parse(&result).unwrap()["theme"], expected["theme"]);
    }
}

#[test]
fn rows_expose_personal_theme_before_appearance() {
    let old = "# >>> combinaut.agents rows\n[theme]\nname = 'nord'\n[ui.sidebar.agents]\nrow_gap = 3\n# <<< combinaut.agents rows\n";
    let result = refresh(old, "Dark", "Slate");
    let data = parse(&result).unwrap();
    assert_eq!(data["theme"]["name"].as_str(), Some("nord"));
    assert!(data["theme"].get("custom").is_none());
    assert_eq!(
        data["ui"]["sidebar"]["agents"]["row_gap"].as_integer(),
        Some(3)
    );
}

#[test]
fn rows_expose_personal_ui_settings_before_tabs() {
    let old = "# >>> combinaut.agents rows\n[ui]\nsidebar_width = 40\n[ui.sidebar.agents]\nrow_gap = 3\n# <<< combinaut.agents rows\n";
    let result = refresh(old, "Dark", "Slate");
    let data = parse(&result).unwrap();
    assert_eq!(data["ui"]["sidebar_width"].as_integer(), Some(40));
    assert_eq!(
        data["ui"]["sidebar"]["agents"]["row_gap"].as_integer(),
        Some(3)
    );
    assert!(data["ui"].get("tab_bar_right").is_some());
}

#[test]
fn untouched_variants_without_records_follow_settings() {
    let expected = refresh("", "System", "Plum");
    for (theme, palette) in [
        ("Light", "Plum"),
        ("Dark", "Plum"),
        ("Dark", "Slate"),
        ("System", "Slate"),
    ] {
        let old = without_records(&refresh("", theme, palette));
        assert_eq!(refresh(&old, "System", "Plum"), expected);
    }
}

#[test]
fn swapped_colours_are_personal() {
    let old = refresh("", "Dark", "Slate")
        .replace("#172032", "swap")
        .replace("#354569", "#172032")
        .replace("swap", "#354569");
    let result = refresh(&old, "Dark", "Plum");
    let data = parse(&result).unwrap();
    let colours = &data["theme"]["custom"];
    assert_eq!(colours["sidebar_bg"].as_str(), Some("#354569"));
    assert_eq!(colours["active_row_bg"].as_str(), Some("#172032"));
}

#[test]
fn uninstall_keeps_personal_lines_in_crlf() {
    let old = refresh("", "Dark", "Plum")
        .replace("name = \"gruvbox\"", "name = \"nord\"")
        .replace('\n', "\r\n");
    let removed = ["rows", "tabs", "theme", "palette"]
        .into_iter()
        .try_fold(old, strip)
        .unwrap();
    assert_eq!(removed, "[ui]\r\n[theme]\r\nname = \"nord\"\r\n");
}
