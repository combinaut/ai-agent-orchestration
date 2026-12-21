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
use serde_json::{Value, json};
use std::{io::Read as _, path::PathBuf, process::ExitCode};
#[derive(clap::Args)]
pub(super) struct Reviews {
    #[command(subcommand)]
    mode: Option<Mode>,
    #[arg(long, global = true)]
    repo: Option<String>,
    #[arg(long, global = true)]
    org: Option<String>,
    #[arg(long, global = true)]
    all: bool,
    #[arg(long, global = true)]
    actionable: bool,
}
#[derive(clap::Subcommand)]
enum Mode {
    Dispatch {
        #[arg(num_args=9..=10,allow_hyphen_values=true)]
        args: Vec<String>,
    },
    List,
    Watch {
        #[arg(long, default_value_t = 120)]
        interval: u64,
    },
    DispatchQueue,
    ClaimDispatched(Mark),
    MarkDispatched(Mark),
    ReleaseDispatched(Mark),
    Remote {
        #[arg(long)]
        cwd: String,
    },
    ReviewIds {
        #[arg(long)]
        login: String,
    },
    LastReview {
        #[arg(long)]
        login: String,
        #[arg(long)]
        sha: String,
        #[arg(long, default_value = "")]
        seen: String,
    },
    WatchEvents {
        log: PathBuf,
    },
}
#[derive(clap::Args)]
struct Mark {
    #[arg(long)]
    url: String,
    #[arg(long)]
    sha: String,
    #[arg(long)]
    agent: Option<String>,
    #[arg(long)]
    pane: Option<String>,
    #[arg(long,default_value="done",value_parser=["pending","done","retry","blocked"])]
    state: String,
    #[arg(long)]
    reason: Option<String>,
    #[arg(long)]
    retake: bool,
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
        match self.mode.as_ref().unwrap_or(&Mode::List) {
            Mode::Dispatch { args } => crate::external::reviews::dispatch::run(args),
            Mode::ReviewIds { login } => submitted(login, None),
            Mode::LastReview { login, sha, seen } => submitted(login, Some((sha, seen))),
            Mode::WatchEvents { log } => list::watch::events(log).map(|()| 0),
            Mode::Remote { cwd } => {
                println!(
                    "{}",
                    list::clones::remote(cwd, self.repo.as_deref().unwrap_or_default())?
                );
                Ok(0)
            }
            Mode::ClaimDispatched(m) => m.apply(&Change::Claim(m.retake)),
            Mode::MarkDispatched(m) => m.apply(&Change::Mark),
            Mode::ReleaseDispatched(m) => m.apply(&Change::Release),
            mode => self.show(mode),
        }
    }
    fn show(&self, mode: &Mode) -> Result<u8> {
        let client = Client::new()?;
        let api = Read {
            client: &client,
            deadline: now().after(45.),
        };
        let scope = api.scope(self.all, self.repo.as_deref(), self.org.as_deref())?;
        if let Mode::Watch { interval } = mode {
            return list::watch::run(&client, &scope, *interval).map(|()| 0);
        }
        println!(
            "{}",
            list::show(
                &client,
                &scope,
                matches!(mode, Mode::DispatchQueue),
                self.actionable
            )?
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
