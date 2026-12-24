use std::path::PathBuf;

#[derive(clap::Args, Default)]
pub(super) struct Scope {
    /// Repository in owner/repo form.
    #[arg(long)]
    pub(super) repo: Option<String>,
    /// GitHub organization name.
    #[arg(long)]
    pub(super) org: Option<String>,
    /// Include all repositories in scope.
    #[arg(long)]
    pub(super) all: bool,
    /// Show only actionable pull requests.
    #[arg(long)]
    pub(super) actionable: bool,
}

#[derive(clap::Args)]
pub(super) struct WatchScope {
    /// Repository in owner/repo form.
    #[arg(long)]
    pub(super) repo: Option<String>,
    /// GitHub organization name.
    #[arg(long)]
    pub(super) org: Option<String>,
    /// Include all repositories in scope.
    #[arg(long)]
    pub(super) all: bool,
    /// Polling interval in seconds (default: 120).
    #[arg(long)]
    pub(super) interval: Option<u64>,
}

#[derive(clap::Args)]
pub(super) struct Dispatch {
    /// Pull request URL.
    #[arg(allow_hyphen_values = true)]
    url: String,
    /// Pull request number.
    #[arg(allow_hyphen_values = true)]
    number: String,
    /// Pull request title.
    #[arg(allow_hyphen_values = true)]
    title: String,
    /// Pull request author login.
    #[arg(allow_hyphen_values = true)]
    author: String,
    /// Head commit SHA.
    #[arg(allow_hyphen_values = true)]
    sha: String,
    /// Review kind (review, re-review, or re-request).
    #[arg(allow_hyphen_values = true)]
    kind: String,
    /// Reviewer agent name.
    #[arg(allow_hyphen_values = true)]
    agent: String,
    /// Working directory for the review checkout.
    #[arg(allow_hyphen_values = true)]
    cwd: String,
    /// Repository in owner/repo form.
    #[arg(allow_hyphen_values = true)]
    repo: String,
    /// Split direction (right, left, up, or down).
    #[arg(allow_hyphen_values = true)]
    direction: Option<String>,
}

impl Dispatch {
    pub(super) fn values(&self) -> Vec<String> {
        let mut out = vec![
            self.url.clone(),
            self.number.clone(),
            self.title.clone(),
            self.author.clone(),
            self.sha.clone(),
            self.kind.clone(),
            self.agent.clone(),
            self.cwd.clone(),
            self.repo.clone(),
        ];
        if let Some(dir) = &self.direction {
            out.push(dir.clone());
        }
        out
    }
}

#[derive(clap::Subcommand)]
pub(super) enum Mode {
    /// Dispatch a pull request review to a worker pane.
    Dispatch(Dispatch),
    /// List pull requests in scope.
    List(Scope),
    /// Poll pull requests for review state changes.
    Watch(WatchScope),
    /// Plan the review dispatch queue.
    DispatchQueue(Scope),
    /// Claim a pull request head in the dispatch ledger.
    ClaimDispatched(Mark),
    /// Record the outcome of a dispatched review.
    MarkDispatched(Mark),
    /// Release a claimed pull request head in the dispatch ledger.
    ReleaseDispatched(Mark),
    /// Resolve the Git remote for a local repository checkout.
    Remote {
        /// Working directory of the checkout.
        #[arg(long)]
        cwd: String,
        /// Repository in owner/repo form.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Print submitted review IDs for a login from stdin JSON.
    ReviewIds {
        /// GitHub login to filter reviews by.
        #[arg(long)]
        login: String,
    },
    /// Print the latest submitted review for a head from stdin JSON.
    LastReview {
        /// GitHub login to filter reviews by.
        #[arg(long)]
        login: String,
        /// Head commit SHA.
        #[arg(long)]
        sha: String,
        /// Comma-separated review IDs already seen.
        #[arg(long, default_value = "")]
        seen: String,
    },
    /// Stream new event lines from a review watch log.
    WatchEvents {
        /// Path to the review watch log file.
        log: PathBuf,
    },
}

#[derive(clap::Args)]
pub(super) struct Mark {
    /// Pull request URL.
    #[arg(long)]
    pub(super) url: String,
    /// Head commit SHA.
    #[arg(long)]
    pub(super) sha: String,
    /// Reviewer agent name.
    #[arg(long)]
    pub(super) agent: Option<String>,
    /// Reviewer pane ID.
    #[arg(long)]
    pub(super) pane: Option<String>,
    /// Ledger state for the review entry.
    #[arg(long,default_value="done",value_parser=["pending","done","retry","blocked"])]
    pub(super) state: String,
    /// Explanation recorded with the ledger state.
    #[arg(long)]
    pub(super) reason: Option<String>,
    /// Re-claim a head that already has a recorded entry.
    #[arg(long)]
    pub(super) retake: bool,
}
