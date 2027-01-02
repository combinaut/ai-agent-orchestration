pub(crate) mod agents;
pub(crate) mod doctor;
pub(crate) mod guard;
pub(crate) mod json;
pub(crate) mod legacy;
pub(crate) mod open_work;
pub(crate) mod pr_tabs;
pub(crate) mod pressure;
pub(crate) mod questions;
pub(crate) mod reviews;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod slots;
pub(crate) mod statusline;
pub mod todo;
pub(crate) mod update;
pub(crate) mod usage;

pub(crate) fn display_version() -> String {
    version_with_label(option_env!("ORCH_BUILD_LABEL"))
}

fn version_with_label(label: Option<&str>) -> String {
    let version = format!("orch {}", update::CURRENT);
    let Some(label) = label.map(str::trim).filter(|label| !label.is_empty()) else {
        return version;
    };
    let label: String = label.chars().filter(|c| !c.is_control()).collect();
    if label.is_empty() {
        return version;
    }
    format!("{version} ({label})")
}

#[test]
fn version_label_is_optional() {
    let plain = format!("orch {}", update::CURRENT);
    assert_eq!(version_with_label(None), plain);
    assert_eq!(version_with_label(Some("  ")), plain);
    assert_eq!(
        version_with_label(Some("test 14c")),
        format!("{plain} (test 14c)")
    );
}

pub(crate) fn normalize_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
#[cfg(feature = "remote")]
pub(crate) mod remote;
