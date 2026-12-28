use crate::external::reviews::sweep::Options;
#[derive(clap::Args)]
pub(crate) struct Run {
    /// Pull request URL.
    #[arg(long)]
    pr: String,
    /// Head commit SHA.
    #[arg(long)]
    head: String,
    /// Base branch ref.
    #[arg(long)]
    base_ref: String,
    /// Reviewer runtime.
    #[arg(long,value_parser=["codex","claude"])]
    runtime: Option<String>,
    /// Reviewer model override.
    #[arg(long)]
    model: Option<String>,
    /// Maximum simultaneous reviewers.
    #[arg(long, default_value_t = 4)]
    concurrency: usize,
    /// Timeout per reviewer in seconds.
    #[arg(long, default_value_t = 900)]
    agent_timeout: u64,
    /// Overall timeout in seconds.
    #[arg(long, default_value_t = 3600)]
    timeout: u64,
    /// Maximum number of review slices.
    #[arg(long, default_value_t = 25)]
    max_slices: usize,
    /// Output path for the sweep record.
    #[arg(long)]
    record: Option<std::path::PathBuf>,
    /// Skip publishing the record as a comment.
    #[arg(long)]
    no_comment: bool,
    /// Skip local transcript verification.
    #[arg(long)]
    no_transcripts: bool,
}
impl Run {
    pub(super) fn options(&self) -> Options {
        Options {
            pr: self.pr.clone(),
            head: self.head.clone(),
            base_ref: self.base_ref.clone(),
            runtime: self.runtime.clone(),
            model: self.model.clone(),
            concurrency: self.concurrency,
            agent_timeout: self.agent_timeout,
            timeout: self.timeout,
            max_slices: self.max_slices,
            record: self.record.clone(),
            no_comment: self.no_comment,
            no_transcripts: self.no_transcripts,
        }
    }
}

use crate::external::reviews::post::{self, Outcome};
pub(super) fn post_review(pr: &str, head: &str, event: &str, id: Option<&str>) -> Outcome<()> {
    use std::io::Read as _;
    let mut data = Vec::new();
    let limit = 16 * 1024 * 1024;
    std::io::stdin()
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|e| (1, e.to_string()))?;
    if data.len() as u64 > limit {
        return Err((1, "oversized review".into()));
    }
    println!("{}", post::run(pr, head, event, id, &data)?);
    Ok(())
}
