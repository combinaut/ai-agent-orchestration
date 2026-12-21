use crate::{
    domain::reviews::{gate::Pr, github::Result},
    external::{
        github::{Client, now},
        reviews::{Read, error, failure, records, snapshot},
    },
};
use std::process::ExitCode;
#[derive(clap::Subcommand)]
pub(super) enum Gate {
    Check {
        pr_url: String,
    },
    RecordAuthor {
        pr_url: String,
        #[arg(long)]
        head: String,
    },
    RecordDefend {
        pr_url: String,
        #[arg(long)]
        head: String,
    },
}
fn check(url: &str) -> Result<String> {
    Pr::parse(url)?;
    let client = Client::new()?;
    let api = Read {
        client: &client,
        deadline: now().after(45.),
    };
    let args = [
        "pr",
        "view",
        "--json",
        "url,headRefOid,baseRefOid,baseRefName,author,reviews,comments",
        "--",
        url,
    ]
    .map(str::to_owned);
    Ok(api.gate(&args, Some(url), false)?.1)
}
fn record(url: &str, head: &str, author: bool) -> Result<String> {
    let path = records::dir(&Pr::parse(url)?, head)?;
    let id = records::worker()?;
    if !author {
        let file = path.join("defend.json");
        records::immutable(&file, head, &id, None)?;
        return Ok(file.display().to_string());
    }
    let client = Client::new()?;
    let api = Read {
        client: &client,
        deadline: now().after(45.),
    };
    let data = api.json(&["pr", "view", "--json", "url,headRefOid", "--", url])?;
    let (target, _) = snapshot(&data, Some(url))?;
    if head != target.head {
        return Err(error(format!("the live PR head is {}", target.head)));
    }
    Ok(records::author(&path, head, id)?.display().to_string())
}
pub(super) fn run(action: &Gate) -> ExitCode {
    let result = match action {
        Gate::Check { pr_url } => check(pr_url),
        Gate::RecordAuthor { pr_url, head } => record(pr_url, head, true),
        Gate::RecordDefend { pr_url, head } => record(pr_url, head, false),
    };
    match result {
        Ok(s) => {
            println!("{s}");
            ExitCode::SUCCESS
        }
        Err(e) if matches!(action, Gate::Check { .. }) => {
            println!("{}", failure(e));
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ERROR {}", super::one_line(&e.to_string()));
            ExitCode::FAILURE
        }
    }
}
