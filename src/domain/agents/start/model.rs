use super::{Error, Launch, Result, Start, Values};
use crate::domain::settings::schema::Setting;

impl Start<'_> {
    fn enabled(&self, values: &Values) -> Result<()> {
        let name = self.tool.name;
        if self.automatic
            || values
                .get("ORCH_PROVIDERS")
                .is_some_and(|v| v.split(',').any(|p| p == name))
        {
            return Ok(());
        }
        Err(Error::Message(format!(
            "{name} is off; add \"{name}\" to providers.enabled (ORCH_PROVIDERS) in {}",
            self.config.display()
        )))
    }

    pub(super) fn model<'b>(&'b self, values: &'b Values) -> Result<&'b str> {
        let Some(models) = &self.tool.models else {
            self.enabled(values)?;
            let tiers = values.get("ORCH_CLAUDE_TIERS").map_or("", String::as_str);
            return tiers.split(',').find(|s| *s == self.tier).ok_or_else(|| {
                Error::Argument(format!("expected an enabled Claude tier: {tiers}"))
            });
        };
        let keys = models.pair.each_ref();
        let review = matches!(self.tool.launch, Launch::Reasoning(_));
        let key = match self.tier {
            "worker" => keys[0],
            "smart" => keys[1],
            "reviewer" if review => keys[0],
            "smart-reviewer" if review => keys[1],
            id if self.tool.launch == Launch::Scoped => return self.listed(id, values),
            tier if !review => {
                return Err(Error::Argument(format!(
                    "tier must be worker or smart, not '{tier}'"
                )));
            }
            _ => {
                return Err(Error::Usage(
                    "expected tier worker, smart, reviewer or smart-reviewer",
                ));
            }
        };
        self.enabled(values)?;
        self.configured(values, key, keys)
    }

    fn listed<'a>(&self, id: &'a str, values: &Values) -> Result<&'a str> {
        if !listed(id, values) {
            return Err(Error::Argument(format!(
                "'{id}' is not worker, smart or one entry of models.pi_models (ORCH_PI_MODELS) in {}",
                self.config.display()
            )));
        }
        self.enabled(values)?;
        Ok(id)
    }

    fn configured<'a>(
        &self,
        values: &'a Values,
        key: &Setting,
        keys: [&Setting; 2],
    ) -> Result<&'a str> {
        let value = values.get(key.env).map_or("", String::as_str);
        if value.is_empty() || value.starts_with(['-', '<']) {
            let name = self.tool.name;
            let setting = format!("{} ({})", key.key, key.env);
            let hint = match self.tool.launch {
                Launch::Reasoning(_) => format!("set {setting}"),
                Launch::Scoped => format!("{name} is not configured; set {setting}"),
                _ => format!(
                    "{name} is not configured; set {} or {} ({}, {})",
                    keys[0].key, keys[1].key, keys[0].env, keys[1].env
                ),
            };
            return Err(Error::Message(format!(
                "{hint} in {}",
                self.config.display()
            )));
        }
        Ok(value)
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
