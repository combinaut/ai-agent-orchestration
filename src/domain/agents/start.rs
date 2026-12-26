mod model;
use super::{
    Error, Result,
    providers::{Launch, Provider},
};
use crate::domain::settings::Values;

pub(crate) struct Start<'a> {
    pub(crate) automatic: bool,
    pub(crate) config: &'a std::path::Path,
    pub(crate) tool: &'static Provider,
    pub(crate) name: &'a str,
    pub(crate) pane: &'a str,
    pub(crate) tier: &'a str,
    pub(crate) extra: &'a [String],
}

pub(crate) enum Prepare<'a> {
    Ready,
    Codex,
    Cursor,
    Pi { deepseek: bool },
    Gemini(&'a [String]),
}

pub(crate) fn valid_pane(pane: &str) -> bool {
    pane.len() <= 64
        && pane
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && pane
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-".contains(&b))
}

pub(crate) fn valid_name(name: &str) -> bool {
    name != "coordinator"
        && name.len() <= 32
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
        && !name.contains("architect")
}

impl<'a> Start<'a> {
    pub(crate) fn plan(&self, settings: &Values) -> Result<(Vec<String>, Prepare<'a>)> {
        check_name(self.name)?;
        if !valid_pane(self.pane) {
            return Err(Error::Usage("bad pane id"));
        }
        let model = self.model(settings)?;
        let mut args = [
            "agent",
            "start",
            self.name,
            "--kind",
            self.tool.kind,
            "--pane",
            self.pane,
            "--",
        ]
        .into_iter()
        .chain(self.tool.prefix.iter().copied())
        .map(String::from)
        .collect::<Vec<_>>();
        if self.tool.launch == Launch::Scoped {
            return self.pi(args, model);
        }
        args.push(model.into());
        let prepare = self.options(settings, &mut args)?;
        Ok((args, prepare))
    }

    fn options(&self, values: &Values, args: &mut Vec<String>) -> Result<Prepare<'a>> {
        match self.tool.launch {
            Launch::Reasoning(key) if self.extra.is_empty() => {
                let effort = effort(values, self.tier);
                args.extend([
                    "-c".into(),
                    "allow_login_shell=false".into(),
                    "-c".into(),
                    format!("{key}={effort}"),
                ]);
                return Ok(Prepare::Codex);
            }
            Launch::Trust(flag) if self.extra.is_empty() => {
                args.push(flag.into());
                return Ok(Prepare::Cursor);
            }
            Launch::Trust(_) if self.extra == ["--no-trust"] => return Ok(Prepare::Cursor),
            Launch::Workspace(flags) if !self.extra.is_empty() => {
                args.extend(flags.iter().copied().map(String::from));
                return Ok(Prepare::Gemini(self.extra));
            }
            Launch::Trust(_) => {
                return Err(Error::Usage(
                    "cursor takes no extra arguments except --no-trust",
                ));
            }
            Launch::Workspace(_) => return Err(Error::Usage("expected report directory")),
            Launch::Named if self.extra.is_empty() => (),
            _ => return Err(Error::Usage("invalid or missing provider arguments")),
        }
        Ok(Prepare::Ready)
    }

    fn pi(&self, mut args: Vec<String>, model: &str) -> Result<(Vec<String>, Prepare<'a>)> {
        if self.extra.iter().any(|s| forbidden(s)) {
            return Err(Error::Usage("forbidden pi option"));
        }
        let (provider, id) = model
            .split_once('/')
            .filter(|(p, m)| !p.is_empty() && !m.is_empty() && !m.starts_with('-'))
            .ok_or(Error::Invalid("pi model must be provider/model-id"))?;
        args.extend([provider, "--model", id, "--models", model].map(String::from));
        args.extend_from_slice(self.extra);
        Ok((
            args,
            Prepare::Pi {
                deepseek: model.to_ascii_lowercase().contains("deepseek"),
            },
        ))
    }
}

pub(crate) fn codex_trust(path: &std::path::Path) -> String {
    let key = toml_edit::Value::from(path.to_string_lossy().as_ref());
    format!("projects={{ {key} = {{ trust_level = \"trusted\" }} }}")
}

fn effort<'a>(values: &'a Values, tier: &str) -> &'a str {
    let setting = super::providers::codex_effort(tier);
    values
        .get(setting.env)
        .filter(|s| !s.is_empty())
        .map_or(setting.default, String::as_str)
}

fn forbidden(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    let flag = lower.split('=').next().unwrap_or_default();
    lower.contains("deepseek")
        || matches!(
            flag,
            "--provider"
                | "--model"
                | "--models"
                | "-e"
                | "--extension"
                | "--api-key"
                | "--session"
                | "--session-id"
                | "--session-dir"
                | "--fork"
                | "--resume"
                | "--continue"
                | "-r"
                | "-c"
                | "-a"
                | "--approve"
        )
}

fn check_name(name: &str) -> Result<()> {
    if name.to_ascii_lowercase().contains("architect") {
        return Err(Error::Usage("agent name cannot contain 'architect'"));
    }
    if !valid_name(name) {
        if name == "coordinator" {
            return Err(Error::Usage("agent name coordinator is reserved"));
        }
        return Err(Error::Usage(
            "agent names must start with a lowercase letter and contain at most 32 lowercase letters, digits, hyphens or underscores",
        ));
    }
    Ok(())
}
