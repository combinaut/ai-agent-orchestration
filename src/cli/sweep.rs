mod run;
use crate::domain::reviews::{Error, Record, Request, Result, Sha};
use crate::external::{git::Git, transcripts::Local};
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub(super) enum Sweep {
    /// Review changed files with parallel reviewers.
    Run(run::Run),
    /// Show review slices for a range of commits.
    Plan {
        /// Base commit or ref.
        #[arg(long)]
        base: String,
        /// Head commit or ref.
        #[arg(long, default_value = "HEAD")]
        head: String,
    },
    /// Show the repository file tree.
    Tree,
    /// Verify local or published sweep evidence.
    #[command(subcommand)]
    Record(RecordAction),
    /// Submit a review from JSON on standard input.
    PostReview {
        /// Pull request URL.
        #[arg(long)]
        pr: String,
        /// Head commit SHA.
        #[arg(long)]
        head: String,
        /// Review verdict.
        #[arg(long,value_parser=["APPROVE","REQUEST_CHANGES","COMMENT"])]
        event: String,
        /// ID of the published sweep record used for this review.
        #[arg(long)]
        sweep_record: Option<String>,
        /// Read review JSON from standard input.
        #[arg(long,value_parser=["-"])]
        input: String,
    },
    /// Verify a sweep record against the requested head.
    Check(Check),
}

#[derive(clap::Args)]
pub(super) struct Check {
    /// Path to the sweep record.
    #[arg(long)]
    record: PathBuf,
    /// Head commit SHA.
    #[arg(long)]
    head: String,
    /// Base commit SHA.
    #[arg(long)]
    base: Option<String>,
    /// Require the specified reviewer session.
    #[arg(long)]
    session: Option<String>,
    /// Require an exact match for the head.
    #[arg(long)]
    exact: bool,
    /// Accept attestation without verifying local transcripts.
    #[arg(long)]
    no_transcripts: bool,
}

impl Check {
    pub(super) fn execute(&self) -> Result<()> {
        let path = self.record.display().to_string();
        let context = |e: Error| Error::Record(path.clone(), Box::new(e));
        let data = crate::external::files::record(&self.record).map_err(context)?;
        let record = Record::parse(&data).map_err(context)?;
        let head = Sha::parse("--head", &self.head)?;
        let base = self
            .base
            .as_deref()
            .map(|s| Sha::parse("--base", s))
            .transpose()?;
        let proof = record
            .check(
                &Request {
                    head: &head,
                    base: base.as_ref(),
                    session: self.session.as_deref(),
                    exact: self.exact,
                    no_transcripts: self.no_transcripts,
                },
                &Git,
                &Local,
            )
            .map_err(context)?;
        self.print_proof(&path, &record, &proof);
        Ok(())
    }

    fn print_proof(&self, path: &str, record: &Record, proof: &crate::domain::reviews::Proof) {
        let note = if proof.attestation {
            "; attestation only"
        } else {
            ""
        };
        let path = super::one_line(path);
        if proof.commits.is_empty() {
            println!("OK: {path} covers {}{note}", self.head);
        } else {
            println!(
                "OK: {path} swept {}{note}; commits since:",
                record.head.as_str()
            );
            print!("{}", proof.commits);
        }
    }
}
use crate::external::{
    github::Client,
    reviews::{Read, approval::Decision, post::Outcome},
};
use std::process::ExitCode;
#[derive(clap::Subcommand)]
pub(super) enum RecordAction {
    /// Verify a local sweep record.
    Check(Check),
    /// Check the published sweep for approval.
    Gate {
        /// Pull request URL.
        #[arg(long)]
        pr: String,
        /// Head commit SHA.
        #[arg(long)]
        head: String,
        #[arg(long, hide = true, conflicts_with = "review_id")]
        discover: bool,
        #[arg(long, hide = true)]
        review_id: Option<u64>,
    },
}
fn gate(pr: &str, head: &str, discover: bool, review: Option<u64>) -> Outcome<()> {
    let fail = |e| (2, format!("cannot check the gate: {e}"));
    let client = Client::new().map_err(fail)?;
    let api = Read {
        client: &client,
        deadline: None,
    };
    match api
        .approve(pr, head, discover.then_some(""), review)
        .map_err(fail)?
    {
        Decision::Disabled => println!("SWEEP_DISABLED"),
        Decision::Refused(s) => return Err((1, s)),
        Decision::Verified(id, hash) => println!("RECORD_ID {hash}\nRECORD_COMMENT {id}"),
        Decision::Reusable(id, hash, s) => {
            println!("RECORD_ID {hash}\nRECORD_COMMENT {id}\nRECORD_REUSABLE");
            return Err((1, s));
        }
    }
    println!("OK: the sweep of {head} allows APPROVE");
    Ok(())
}
pub(super) fn run(action: &Sweep) -> ExitCode {
    let result = match action {
        Sweep::Run(args) => crate::external::reviews::sweep::execute(&args.options()),
        Sweep::Plan { base, head } => crate::external::reviews::sweep::show(Some((base, head))),
        Sweep::Tree => crate::external::reviews::sweep::show(None),
        Sweep::Check(check) | Sweep::Record(RecordAction::Check(check)) => {
            return check
                .execute()
                .map_or_else(|e| failure(&e.to_string()), |()| ExitCode::SUCCESS);
        }
        Sweep::Record(RecordAction::Gate {
            pr,
            head,
            discover,
            review_id,
        }) => gate(pr, head, *discover, *review_id),
        Sweep::PostReview {
            pr,
            head,
            event,
            sweep_record,
            ..
        } => run::post_review(pr, head, event, sweep_record.as_deref()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, msg)) => {
            if code >= 128 {
                return ExitCode::from(code);
            }
            eprintln!("ERROR: {}", super::one_line(&msg));
            ExitCode::from(code)
        }
    }
}

pub(super) fn failure(message: &str) -> ExitCode {
    eprintln!("ERROR: {}", super::one_line(message.trim_end()));
    ExitCode::FAILURE
}
