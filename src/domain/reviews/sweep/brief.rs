use super::{Slice, jobs::Job};
use crate::domain::reviews::gate::field;
use serde_json::{Value, json};
const RULES: &str = include_str!("../../../../skills/finalize-sweep/SKILL.md");
const CLASSES: &str = include_str!("../../../../skills/review-prs/references/finding-classes.txt");
const ROLES: [(&str, &str); 2] = [
    (
        "sweep-comments",
        include_str!("../../../../skills/finalize-code-comments/SKILL.md"),
    ),
    (
        "sweep-footprint",
        include_str!("../../../../skills/finalize-change-footprint/SKILL.md"),
    ),
];

const ANSWER: &str = r#"- Answer with one JSON object and nothing else: {"findings": [{"file", "line", "category", "summary", "evidence"}]}. Use line 0 when no line applies, and an empty list when you find nothing."#;
const BIG: &str = "- **Big repo search.** Search with `rg` scoped to the directories the diff touches; never run `git grep` or whole-tree `git cat-file` batch reads (`--batch`, `--batch-check` or `--batch-all-objects`); read another ref with `git show <ref>:<path>`.";
pub(crate) struct Brief<'a> {
    pub binding: Value,
    pub folder: &'a str,
    pub big: bool,
}
impl Brief<'_> {
    fn header(role: &str, binding: &Value, kind: &str) -> String {
        let head = field(binding, "head");
        format!("ROLE: {role}\nfinalize-sweep {kind} {head}\nSweep binding: {binding}")
    }
    fn rules(&self, context: bool) -> String {
        let rules = RULES
            .split_once("- **No context.**")
            .and_then(|p| p.1.split_once("\nBefore starting them"))
            .map_or("", |p| p.0.trim_end());
        let rules = if context {
            rules.split_once('\n').map_or("", |p| p.1).to_owned()
        } else {
            format!("- **No context.**{rules}")
        };
        let big = if self.big {
            format!("\n{BIG}")
        } else {
            String::new()
        };
        format!(
            "Rules. They override any step of the skill that edits files or asks for approval.\n{rules}{big}\n{ANSWER}"
        )
    }
    pub(crate) fn sweep(&self, slices: &[Slice], pr: &Value) -> Vec<Job> {
        let count = 2 * slices.len() + 1;
        (0..count)
            .map(|index| self.job(index, count, slices.get(index / 2), pr))
            .collect()
    }
    fn job(&self, index: usize, count: usize, slice: Option<&Slice>, pr: &Value) -> Job {
        let mut binding = self.binding.clone();
        binding["sweep_agents"] = json!(count);
        binding["sweep_index"] = json!(index);
        let (role, name, task) = match slice {
            Some(slice) => self.slice(slice, index),
            None => ("pr-text", "pr-text".into(), self.pr(pr)),
        };
        let header = Self::header(role, &binding, "sweep agent");
        Job {
            name,
            prompt: format!("{header}\n{task}"),
            ids: vec![],
        }
    }
    fn pr(&self, pr: &Value) -> String {
        format!(
            include_str!("pr.txt"),
            base = field(&self.binding, "base"),
            head = field(&self.binding, "head"),
            diff = format_args!("{}/pr.diff", self.folder),
            rules = self.rules(true),
            title = field(pr, "title"),
            body = field(pr, "body")
        )
    }
    fn slice(&self, slice: &Slice, index: usize) -> (&'static str, String, String) {
        let (role, text) = ROLES[index % 2];
        let paths = slice
            .files
            .iter()
            .map(|f| {
                let suffix = f.old.as_ref().map_or_else(String::new, |s| {
                    format!(" (renamed from {s}; pass both names)")
                });
                format!("- {}{suffix}", f.path)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let skill = if index.is_multiple_of(2) {
            "finalize-code-comments"
        } else {
            "finalize-change-footprint"
        };
        let task = format!(
            include_str!("slice.txt"),
            skill = skill,
            base = field(&self.binding, "base"),
            head = field(&self.binding, "head"),
            diff = format_args!("{}/slice-{}.diff", self.folder, index / 2 + 1),
            rules = self.rules(false),
            paths = paths,
            text = text
        );
        (role, format!("{role} {}", slice.name), task)
    }
    pub(crate) fn validators(
        &self,
        found: &[Value],
        context: &str,
    ) -> Result<Vec<Job>, serde_json::Error> {
        let count = found.len().div_ceil(40).min(12);
        (0..count)
            .map(|index| {
                let chunk = found.iter().skip(index).step_by(count).collect::<Vec<_>>();
                let ids = chunk.iter().map(|v| field(v, "id").to_owned()).collect();
                let data = serde_json::to_string_pretty(&chunk)?;
                let prompt = self.validator(&data, context);
                Ok(Job {
                    name: format!("validator {}", index + 1),
                    prompt,
                    ids,
                })
            })
            .collect()
    }
    fn validator(&self, data: &str, context: &str) -> String {
        let header = Self::header("validator", &self.binding, "validator");
        let impact = RULES
            .lines()
            .find(|s| s.starts_with("- **Impact.**"))
            .unwrap_or_default();
        let task = format!(
            include_str!("validator.txt"),
            head = field(&self.binding, "head"),
            merge_base = field(&self.binding, "base"),
            diff = format_args!("{}/pr.diff", self.folder),
            CLASSES = CLASSES.trim(),
            impact = impact,
            big_repo_line = if self.big {
                format!("\n{BIG}")
            } else {
                String::new()
            },
            context = context,
            data = data
        );
        format!("{header}\n{task}")
    }
}
