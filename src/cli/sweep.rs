use crate::domain::reviews::{Error, Record, Request, Result, Sha};
use crate::external::{git::Git, transcripts::Local};
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub(super) enum Sweep {
    /// Verify a sweep record against the requested head.
    Check(Check),
}

#[derive(clap::Args)]
pub(super) struct Check {
    #[arg(long)]
    record: PathBuf,
    #[arg(long)]
    head: String,
    #[arg(long)]
    base: Option<String>,
    #[arg(long)]
    session: Option<String>,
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
