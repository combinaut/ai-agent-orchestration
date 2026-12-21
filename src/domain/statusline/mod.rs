mod links;
pub(crate) use links::Repository;
use serde_json::Value;

pub(crate) struct Prompt(pub Value);
impl Prompt {
    pub(crate) fn tokens(&self) -> Option<u64> {
        let values = self.0["context_window"]["current_usage"].as_object()?;
        let mut total = 0u64;
        for key in [
            "input_tokens",
            "cache_creation_input_tokens",
            "cache_read_input_tokens",
        ] {
            let n = values
                .get(key)
                .filter(|v| !v.is_null())
                .map_or(Some(0), Value::as_u64)?;
            total = total.checked_add(n)?;
        }
        Some(total)
    }
    pub(crate) fn usage(&self) -> Value {
        let mut data = serde_json::json!({"model":self.0["model"]["id"],"cost_usd":self.0["cost"]["total_cost_usd"]});
        for key in ["seven_day", "five_hour", "spend_limit"] {
            let limit = &self.0["rate_limits"][key];
            data[format!("{key}_pct")] = limit["used_percentage"].clone();
            data[format!("{key}_resets_at")] = limit["resets_at"].clone();
        }
        if let Some(map) = data.as_object_mut() {
            map.retain(|_, v| !v.is_null());
        }
        data
    }
    fn context(&self) -> Option<String> {
        let pct = self.0["context_window"]["remaining_percentage"]
            .as_f64()?
            .round_ties_even();
        let color = if pct <= 15. {
            "1;31"
        } else if pct <= 35. {
            "1;33"
        } else {
            "0;37"
        };
        let mut result = paint(color, &format!("{pct:.0}%"));
        if let Some(n) = self.tokens() {
            result.push(' ');
            result.push_str(&paint(color, &format!("{}k", n.saturating_add(500) / 1000)));
        }
        Some(result)
    }
    fn segment(&self, block: &str, repo: &Repository, usage: Option<&str>) -> Option<String> {
        let (color, label) = match block {
            "context" => return self.context(),
            "usage" => return usage.map(str::to_owned),
            "model" => ("32", self.0["model"]["display_name"].as_str()?),
            "style" => (
                "35",
                self.0["output_style"]["name"]
                    .as_str()
                    .filter(|s| *s != "default")?,
            ),
            _ => return repo.segment(block),
        };
        (!label.is_empty()).then(|| paint(color, label))
    }
    pub(crate) fn render(&self, blocks: &str, repo: &Repository, usage: Option<&str>) -> String {
        let mut seen = std::collections::HashSet::new();
        blocks
            .split(',')
            .filter(|b| seen.insert(*b))
            .filter_map(|b| self.segment(b, repo, usage))
            .collect::<Vec<_>>()
            .join(" \x1b[2m|\x1b[0m ")
    }
}
fn paint(color: &str, text: &str) -> String {
    format!("\x1b[{color}m{text}\x1b[0m")
}

#[test]
fn thresholds() {
    for (pct, c) in [(15, "1;31"), (16, "1;33"), (35, "1;33"), (36, "0;37")] {
        let p = Prompt(serde_json::json!({"context_window":{"remaining_percentage":pct}}));
        assert_eq!(p.context(), Some(paint(c, &format!("{pct}%"))));
    }
}
