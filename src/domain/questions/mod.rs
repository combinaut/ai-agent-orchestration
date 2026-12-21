pub(crate) mod reminder;
pub(crate) mod text;
use super::agents::start::valid_pane;
use serde_json::Value;

pub(crate) fn valid(slug: &str) -> bool {
    slug.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

pub(crate) struct Panes<'a>(pub &'a [Value]);

fn title(row: &Value) -> &str {
    ["label", "terminal_title_stripped", "title"]
        .iter()
        .find_map(|key| row[key].as_str().filter(|s| !s.is_empty()))
        .unwrap_or_default()
}
fn id(row: &Value) -> Option<&str> {
    row["pane_id"].as_str().filter(|p| valid_pane(p))
}
impl<'a> Panes<'a> {
    fn last(&self, matches: impl Fn(&Value) -> bool) -> Option<&'a str> {
        self.0.iter().rev().filter(|p| matches(p)).find_map(id)
    }
    pub(crate) fn live(&self, pane: &str) -> Option<&'a str> {
        self.last(|p| p["pane_id"] == pane)
    }
    pub(crate) fn exact(&self, name: &str) -> Option<&'a str> {
        self.last(|p| title(p) == name)
    }
    pub(crate) fn fallback(&self) -> Option<&'a str> {
        self.last(|p| title(p).starts_with("Q: "))
            .or_else(|| self.exact("To-do"))
            .or_else(|| {
                self.0
                    .iter()
                    .filter(|p| p["tokens"].get("todo").is_some())
                    .find_map(id)
            })
            .or_else(|| self.last(|p| p["tokens"]["role"] == "coordinator"))
    }
}

#[test]
fn anchor_order_and_slug() {
    use serde_json::json;
    let rows = json!([{"pane_id":"a","tokens":{"role":"coordinator"}},{"pane_id":"b","tokens":{"todo":false}},{"pane_id":"c","label":"To-do"},{"pane_id":"d","label":"Q: old"},{"pane_id":"e","title":"Q: newer"},{"pane_id":"f","label":"To-do extra","title":"Q: old"}]);
    let rows = rows.as_array().unwrap();
    for (i, name) in ["a", "b", "c", "d", "e", "e"].into_iter().enumerate() {
        assert_eq!(Panes(&rows[..=i]).fallback(), Some(name));
    }
    assert_eq!(Panes(rows).exact("Q: old"), Some("d"));
    assert!(valid("1-ab"));
    for name in ["", "-a", "a--b", "../a", "A", "a-"] {
        assert!(!valid(name));
    }
}
