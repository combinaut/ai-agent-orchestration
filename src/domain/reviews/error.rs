#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}: {1}")]
    Record(String, #[source] Box<Self>),
    #[error("{role} {id}: {reason}")]
    Agent {
        role: &'static str,
        id: String,
        #[source]
        reason: Box<Self>,
    },
    #[error("not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("cannot read: {0}")]
    Io(String),
    #[error("agy conversation cannot read: {0}")]
    Database(String),
    #[error("git cannot resolve {0}")]
    Unresolved(String),
    #[error("{0} '{1}' is not a full 40-character SHA")]
    Sha(String, String),
    #[error("duplicate path {0}")]
    DuplicatePath(String),
    #[error("missing field {0}")]
    MissingField(String),
    #[error("{0}: {1}")]
    Schema(String, String),
    #[error("{0} findings and no validator id")]
    NoValidator(usize),
    #[error("base {0}, expected {1}")]
    BaseMismatch(String, String),
    #[error("version must be integer 1")]
    Version,
    #[error("kind must be full")]
    Kind,
    #[error("mode must be agents")]
    Mode,
    #[error("pr_text must be integer 1")]
    PrText,
    #[error("deviation must be null")]
    Deviation,
    #[error("plan must contain one entry per slice")]
    PlanCount,
    #[error("binary files belong only in the binary slice")]
    Binary,
    #[error("slice line count overflow")]
    Overflow,
    #[error("slice needs files with matching line totals")]
    LineTotal,
    #[error("only a single file may exceed 400 lines")]
    Oversized,
    #[error("expected clean tree at head")]
    DirtyTree,
    #[error("invalid run_nonce")]
    Nonce,
    #[error("invalid GitHub PR URL")]
    Pr,
    #[error("missing agent model")]
    Model,
    #[error("expected two distinct agents per slice plus one for PR text")]
    Agents,
    #[error("expected distinct validators separate from sweep agents")]
    Validators,
    #[error("record claims {0} findings but lists {1} items and {2} dropped")]
    FindingCount(usize, usize, usize),
    #[error("empty finding id, file, category or summary")]
    EmptyFinding,
    #[error("invalid dispute reference")]
    Dispute,
    #[error("finding {0} in wrong verdict group")]
    Group(String),
    #[error("finding {0} raises {1} to {2}, record declares {3}")]
    TooFew(String, String, usize, usize),
    #[error("duplicate finding id {0}")]
    DuplicateFinding(String),
    #[error("record declares {1} {0} verdicts but lists {2}")]
    TooMany(String, usize, usize),
    #[error("open_fix is {0}, found {1} undisputed fixes")]
    OpenFix(usize, usize),
    #[error("the record must be a JSON object")]
    Object,
    #[error("findings must be a non-negative integer")]
    Count,
    #[error("validator_ids must be a list of strings")]
    Ids,
    #[error("head equals base; the sweep covered an empty diff")]
    EmptyDiff,
    #[error("swept commit differs from exact head")]
    Exact,
    #[error("base is not an ancestor of the swept commit")]
    BaseAncestry,
    #[error("swept commit is not an ancestor of the PR head")]
    HeadAncestry,
    #[error("--session <worker session id> is required")]
    Session,
    #[error("agent id is not a plain id")]
    AgentId,
    #[error("was written before commit")]
    Stale,
    #[error("transcript verdict ids do not cover every record finding")]
    Unjudged,
    #[error("sweep transcript findings do not match record findings")]
    SweepMismatch,
    #[error("no supported transcript")]
    NoTranscript,
    #[error("transcript is not a regular file")]
    NotFile,
    #[error("agy conversation cannot read: step payload is not a blob")]
    Blob,
    #[error("agy conversation database is a symbolic link: {0}")]
    LinkedDatabase(String),
    #[error("agy system step 0 has kind {0}, expected 101")]
    SystemKind(u32),
    #[error("invalid agy conversation step")]
    Step,
    #[error("ambiguous agy conversation step")]
    Ambiguous,
    #[error("missing agy conversation brief")]
    MissingBrief,
    #[error("no sweep record")]
    NoRecord,
    #[error("git timed out")]
    GitTimeout,
    #[error("git log failed")]
    Log,
    #[error("git cannot read commit time")]
    CommitTime,
    #[error("invalid git commit time")]
    InvalidTime,
    #[error("transcript session id does not match agent id")]
    WrongSession,
    #[error("sweep has findings but record claims none")]
    UnexpectedFindings,
    #[error("missing validator marker, head or session in initial brief")]
    Brief,
    #[error("wrong initial user message marker or head")]
    Marker,
    #[error("malformed sweep binding: {0}")]
    BindingJson(String),
    #[error("sweep binding {0}")]
    Binding(&'static str),
    #[error("wrong sweep job count")]
    JobCount,
    #[error("invalid sweep job index")]
    JobIndex,
    #[error("repeated sweep job index")]
    RepeatedJob,
    #[error("initial user message repeats a finding id")]
    RepeatedDescription,
    #[error("transcript has no validator verdicts")]
    NoVerdicts,
    #[error("unknown verdict id {0}")]
    UnknownId(String),
    #[error("duplicate or unassigned verdict id {0}")]
    Unassigned(String),
    #[error("another validator covered finding {0}")]
    AlreadyJudged(String),
    #[error("finding {0} differs from initial validator brief")]
    FindingMismatch(String),
    #[error("missing or malformed initial findings")]
    Description,
    #[error("record verdict, class or reason for finding {0} differs from transcript")]
    Decision(String),
    #[error("verdicts do not cover initial findings")]
    Pending,
    #[error("missing or malformed final answer")]
    Answer,
    #[error("invalid transcript row")]
    Row,
}
