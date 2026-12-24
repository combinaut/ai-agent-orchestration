use crate::external::reviews::sweep::Options;
#[derive(clap::Args)]
pub(crate) struct Run {
    #[arg(long)]
    pr: String,
    #[arg(long)]
    head: String,
    #[arg(long)]
    base_ref: String,
    #[arg(long,value_parser=["codex","claude"])]
    runtime: Option<String>,
    #[arg(long)]
    model: Option<String>,
    #[arg(long, default_value_t = 4)]
    concurrency: usize,
    #[arg(long, default_value_t = 900)]
    agent_timeout: u64,
    #[arg(long, default_value_t = 3600)]
    timeout: u64,
    #[arg(long, default_value_t = 25)]
    max_slices: usize,
    #[arg(long)]
    record: Option<std::path::PathBuf>,
    #[arg(long)]
    no_comment: bool,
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
