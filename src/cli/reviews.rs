mod args;
use crate::{
    domain::reviews::{
        gate::field,
        github::{Error, Result},
        list::ledger::{self, Change},
    },
    external::{
        github::{Client, now},
        reviews::{Read, approval::rows, error, list},
    },
};
use args::{Mark, Mode, Scope, WatchScope};
use serde_json::{Value, json};
use std::{io::Read as _, process::ExitCode};

#[derive(clap::Args)]
pub(super) struct Reviews {
    #[command(subcommand)]
    mode: Option<Mode>,
    /// Repository in owner/repo form.
    #[arg(long)]
    repo: Option<String>,
    /// GitHub organization name.
    #[arg(long)]
    org: Option<String>,
    /// Include all repositories in scope.
    #[arg(long)]
    all: bool,
    /// Show only actionable pull requests.
    #[arg(long)]
    actionable: bool,
    /// Polling interval in seconds for watch.
    #[arg(long, hide = true)]
    interval: Option<u64>,
}
impl Mark {
    fn apply(&self, change: &Change) -> Result<u8> {
        let mut record = json!({"agent":self.agent,"pane":self.pane,"state":self.state});
        if let Some(reason) = &self.reason {
            record["reason"] = json!(reason);
        }
        let saved = list::ledger::update(&self.url, &self.sha, change, record)?;
        let Some(saved) = saved else {
            println!("TAKEN {}", self.sha);
            return Ok(3);
        };
        match change {
            Change::Claim(_) => println!("CLAIMED {}", self.sha),
            Change::Mark => println!("{saved}"),
            Change::Release => (),
        }
        Ok(0)
    }
}
fn submitted(login: &str, latest: Option<(&str, &str)>) -> Result<u8> {
    let mut bytes = vec![];
    std::io::stdin()
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(error("oversized review snapshot"));
    }
    let pages: Value = serde_json::from_slice(&bytes)?;
    let list = ledger::submitted(rows(&pages), login);
    let Some((sha, seen)) = latest else {
        println!("{}", ledger::ids(&list));
        return Ok(0);
    };
    if let Some(r) = ledger::latest(&list, sha, seen) {
        println!(
            "LASTREVIEW {} {} {}",
            field(r, "state"),
            field(r, "submitted_at"),
            field(r, "html_url")
        );
    }
    Ok(0)
}
impl Reviews {
    fn execute(&self) -> Result<u8> {
        let default = Mode::List(Scope::default());
        match self.mode.as_ref().unwrap_or(&default) {
            Mode::Dispatch(task) => crate::external::reviews::dispatch::run(&task.values()),
            Mode::ReviewIds { login } => submitted(login, None),
            Mode::LastReview { login, sha, seen } => submitted(login, Some((sha, seen))),
            Mode::WatchEvents { log } => list::watch::events(log).map(|()| 0),
            Mode::Remote { cwd, repo } => {
                let target = repo.as_deref().or(self.repo.as_deref()).unwrap_or_default();
                println!("{}", list::clones::remote(cwd, target)?);
                Ok(0)
            }
            Mode::ClaimDispatched(m) => m.apply(&Change::Claim(m.retake)),
            Mode::MarkDispatched(m) => m.apply(&Change::Mark),
            Mode::ReleaseDispatched(m) => m.apply(&Change::Release),
            Mode::List(scope) => self.show(scope, false),
            Mode::DispatchQueue(scope) => self.show(scope, true),
            Mode::Watch(watch) => self.watch(watch),
        }
    }
    fn watch(&self, watch: &WatchScope) -> Result<u8> {
        let client = Client::new()?;
        let api = Read {
            client: &client,
            deadline: Some(now().after(45.)),
        };
        let scope = api.scope(
            watch.all || self.all,
            watch.repo.as_deref().or(self.repo.as_deref()),
            watch.org.as_deref().or(self.org.as_deref()),
        )?;
        let interval = watch.interval.or(self.interval).unwrap_or(120);
        list::watch::run(&client, &scope, interval).map(|()| 0)
    }
    fn show(&self, sub: &Scope, queue: bool) -> Result<u8> {
        let client = Client::new()?;
        let api = Read {
            client: &client,
            deadline: Some(now().after(45.)),
        };
        let scope = api.scope(
            sub.all || self.all,
            sub.repo.as_deref().or(self.repo.as_deref()),
            sub.org.as_deref().or(self.org.as_deref()),
        )?;
        println!(
            "{}",
            list::show(&client, &scope, queue, sub.actionable || self.actionable)?
        );
        Ok(0)
    }
}
pub(super) fn run(args: &Reviews) -> ExitCode {
    match args.execute() {
        Ok(n) => ExitCode::from(n),
        Err(e) => {
            if !matches!(e, Error::Signal(_)) {
                eprintln!("{e}");
            }
            ExitCode::from(e.status())
        }
    }
}
