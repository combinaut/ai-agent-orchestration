use super::{
    Error, Result,
    providers::{Launch, Provider},
};
use crate::domain::settings::Values;

pub(crate) struct Start<'a> {
    pub(crate) tool: &'static Provider,
    pub(crate) name: &'a str,
    pub(crate) pane: &'a str,
    pub(crate) tier: &'a str,
    pub(crate) extra: &'a [String],
}

pub(crate) enum Prepare<'a> {
    Ready,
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

fn valid_name(name: &str) -> bool {
    name.len() <= 32
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
        && !name.contains("architect")
}

impl<'a> Start<'a> {
    pub(crate) fn plan(&self, settings: &Values) -> Result<(Vec<String>, Prepare<'a>)> {
        if !valid_name(self.name) || !valid_pane(self.pane) {
            return Err(Error::Usage("bad worker name or pane id"));
        }
        let model = self.model(settings)?;
        if !settings
            .get("ORCH_PROVIDERS")
            .map_or("", String::as_str)
            .split(',')
            .any(|p| p == self.tool.name)
        {
            return Err(Error::Message(format!(
                "{} is off in providers.enabled",
                self.tool.name
            )));
        }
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
            }
            Launch::Trust(flag) if self.extra.is_empty() => args.push(flag.into()),
            Launch::Trust(_) if self.extra == ["--no-trust"] => (),
            Launch::Workspace(flags) if !self.extra.is_empty() => {
                args.extend(flags.iter().copied().map(String::from));
                return Ok(Prepare::Gemini(self.extra));
            }
            Launch::Named if self.extra.is_empty() => (),
            _ => return Err(Error::Usage("invalid or missing provider arguments")),
        }
        Ok(Prepare::Ready)
    }

    fn model<'b>(&'b self, values: &'b Values) -> Result<&'b str> {
        let Some(models) = &self.tool.models else {
            return values
                .get("ORCH_CLAUDE_TIERS")
                .map_or("", String::as_str)
                .split(',')
                .find(|s| *s == self.tier)
                .ok_or(Error::Usage("expected enabled Claude tier"));
        };
        let keys = models.pair.each_ref().map(|s| s.env);
        let review = matches!(self.tool.launch, Launch::Reasoning(_));
        let key = match self.tier {
            "worker" => keys[0],
            "smart" => keys[1],
            "reviewer" if review => keys[0],
            "smart-reviewer" if review => keys[1],
            id if self.tool.launch == Launch::Scoped && listed(id, values) => return Ok(id),
            _ => return Err(Error::Usage("invalid worker tier or unlisted model")),
        };
        let value = values.get(key).map_or("", String::as_str);
        if value.is_empty() || value.starts_with(['-', '<']) {
            return Err(Error::Message(format!(
                "{} is not configured. Set {key}",
                self.tool.name
            )));
        }
        Ok(value)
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

fn listed(id: &str, values: &Values) -> bool {
    !id.starts_with('-')
        && !id.contains([',', '*', '?', '[', ']'])
        && !id.contains(char::is_whitespace)
        && values
            .get("ORCH_PI_MODELS")
            .is_some_and(|list| list.split(',').any(|entry| entry == id))
}

fn effort<'a>(values: &'a Values, tier: &str) -> &'a str {
    let (key, default) = match tier {
        "worker" => ("ORCH_CODEX_WORKER_REASONING_EFFORT", "medium"),
        "smart" => ("ORCH_CODEX_SMART_REASONING_EFFORT", "medium"),
        _ => ("ORCH_CODEX_REVIEW_REASONING_EFFORT", "high"),
    };
    values
        .get(key)
        .filter(|s| !s.is_empty())
        .map_or(default, String::as_str)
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
