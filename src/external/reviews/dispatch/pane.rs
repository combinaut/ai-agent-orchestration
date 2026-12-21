use super::{Result, Task, checkout::Checkout, command::capture, error};
use crate::{
    domain::{
        agents::{Herdr, start::valid_pane},
        reviews::{gate::field, token},
        settings::Values,
    },
    external::{agents, settings},
};
use std::env;
use subprocess::Exec;
pub(super) struct Pane {
    pub id: String,
    pub owned: bool,
    client: agents::Client,
    values: Values,
}
impl Pane {
    pub(super) fn open(task: &Task<'_>, checkout: &Checkout) -> Result<Self> {
        let values = settings::values().map_err(error)?;
        let client = agents::Client::new(&values, None);
        let existing = env::var("PANE").ok().filter(|s| !s.is_empty());
        let owned = existing.is_none();
        let id = if let Some(id) = existing {
            id
        } else {
            let data = client
                .query(&[
                    "pane",
                    "split",
                    "--current",
                    "--direction",
                    task.direction,
                    "--cwd",
                    &checkout.path.to_string_lossy(),
                    "--no-focus",
                ])
                .map_err(error)?;
            field(&data["pane"], "pane_id").to_owned()
        };
        if !valid_pane(&id) {
            return Err(error("invalid pane id"));
        }
        println!("PANE {id} AGENT {} PR {}", task.agent, task.url);
        Ok(Self {
            id,
            owned,
            client,
            values,
        })
    }
    fn call(&self, args: &[&str], timeout: u64) -> Result<String> {
        capture(
            Exec::cmd(&self.client.bin).args(args.iter().copied()),
            timeout,
        )?
        .success()
    }
    pub(super) fn start(
        &self,
        task: &Task<'_>,
        checkout: &Checkout,
        model: &str,
    ) -> Result<String> {
        let effort = self
            .values
            .get("ORCH_CODEX_REVIEW_REASONING_EFFORT")
            .filter(|s| !s.is_empty())
            .map_or("high", String::as_str);
        let flags = format!("model_reasoning_effort={effort}");
        self.call(
            &[
                "agent",
                "start",
                task.agent,
                "--kind",
                "codex",
                "--pane",
                &self.id,
                "--",
                "--no-daemon",
                "--model",
                model,
                "--cd",
                &checkout.path.to_string_lossy(),
                "-c",
                "project_doc_max_bytes=0",
                "-c",
                &flags,
            ],
            45,
        )?;
        self.idle(task.agent, 120)?;
        self.verify(task)
    }
    fn verify(&self, task: &Task<'_>) -> Result<String> {
        let screen = self
            .call(
                &[
                    "agent",
                    "read",
                    task.agent,
                    "--source",
                    "recent-unwrapped",
                    "--lines",
                    "30",
                ],
                10,
            )?
            .to_lowercase();
        if screen.contains("need review before") || screen.contains("needs review before") {
            return Err(error("HOOKS UNTRUSTED hooks need review"));
        }
        let result = self
            .client
            .query(&["agent", "get", task.agent])
            .map_err(error)?;
        let row = &result["agent"];
        let session = field(&row["agent_session"], "value");
        if row["agent"] != "codex" || row["pane_id"] != self.id || !token(session) {
            return Err(error("could not verify the Codex reviewer session"));
        }
        Ok(session.into())
    }
    fn idle(&self, name: &str, seconds: u64) -> Result<()> {
        self.call(
            &[
                "agent",
                "wait",
                name,
                "--until",
                "idle",
                "--timeout",
                &(seconds * 1000).to_string(),
            ],
            seconds + 5,
        )?;
        Ok(())
    }
    pub(super) fn send(&self, name: &str, session: &str, prompt: &str) -> Result<()> {
        let reply = capture(
            Exec::cmd("codex").args(["queue", "--thread", session, "--message", prompt]),
            30,
        )?;
        println!("PROMPT_EXIT {}", reply.code);
        reply.success()?;
        self.idle(name, 1800)
    }
    pub(super) fn close(&self, task: &Task<'_>, checkout: &Checkout) -> Result<bool> {
        if !self.owned {
            println!("LEFT OPEN {}", self.id);
            return Ok(false);
        }
        let home = env::home_dir().ok_or_else(|| error("missing HOME"))?;
        agents::pane::close(&self.client, &self.id, &self.values, &home).map_err(error)?;
        println!("CLOSED {}", self.id);
        checkout.remove(task)?;
        Ok(true)
    }
}
