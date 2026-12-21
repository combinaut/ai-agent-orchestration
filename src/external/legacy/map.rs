use super::{Duration, Error, Instant, Result, Rules, Session, git, variable};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::PathBuf,
};

pub(crate) fn map(repo: &str) -> Result<()> {
    let session = Session(Instant::now() + Duration::from_secs(600));
    session
        .git(repo, &["rev-parse", "--git-dir"])
        .map_err(|_| Error::Invalid(format!("{repo} is not a git repository")))?;
    session.git(repo, &["fetch", "-q", "origin", "main"])?;
    let listed = session.git(
        repo,
        &[
            "ls-tree",
            "--name-only",
            "origin/main",
            "--",
            ".orchestration.toml",
        ],
    )?;
    let text = if listed.is_empty() {
        String::new()
    } else {
        session.git(repo, &["show", "origin/main:.orchestration.toml"])?
    };
    let Some(rules) = session.rules(
        &format!("{repo}@origin/main:.orchestration.toml"),
        &text,
        Some(repo),
    )?
    else {
        eprintln!(
            "legacy-map.sh: {repo} has no [[legacy.rules]] in its repo settings; nothing to map"
        );
        return Ok(());
    };
    make_map(&session, repo, &rules).map_err(|e| Error::Invalid(e.to_string()))
}
fn make_map(session: &Session, repo: &str, rules: &Rules) -> Result<()> {
    let tree = session.run(
        git(repo).args(["ls-tree", "-rlz", "origin/main"]),
        vec![],
        60,
    )?;
    let tree = String::from_utf8_lossy(&tree);
    let mut rows = BTreeSet::new();
    let mut batch = Vec::new();
    let mut size = 0;
    for blob in tree
        .split('\0')
        .filter_map(Blob::parse)
        .filter(|b| !rules.select(b.path).empty())
    {
        if !batch.is_empty() && (size + blob.size > 8_000_000 || batch.len() == 1024) {
            session.collect(repo, &batch, rules, &mut rows)?;
            batch.clear();
            size = 0;
        }
        size += blob.size;
        batch.push(blob);
    }
    session.collect(repo, &batch, rules, &mut rows)?;
    publish(&rows)
}
struct Blob<'a> {
    id: &'a str,
    path: &'a str,
    size: usize,
}
impl<'a> Blob<'a> {
    fn parse(raw: &'a str) -> Option<Self> {
        let (meta, path) = raw.split_once('\t')?;
        let mut fields = meta.split_whitespace();
        if fields.nth(1)? != "blob" {
            return None;
        }
        Some(Self {
            id: fields.next()?,
            path,
            size: fields.next()?.parse().ok()?,
        })
    }
    fn read<'b>(&self, data: &mut &'b [u8]) -> Result<&'b [u8]> {
        let err = || {
            Error::Invalid(format!(
                "cannot read {} on origin/main: short read",
                self.path
            ))
        };
        let header = format!("{} blob {}\n", self.id, self.size);
        let rest = data.strip_prefix(header.as_bytes()).ok_or_else(err)?;
        let (bytes, end) = rest.split_at_checked(self.size).ok_or_else(err)?;
        *data = end.strip_prefix(b"\n").ok_or_else(err)?;
        Ok(bytes)
    }
}
type Rows<'a> = BTreeSet<(&'a str, &'a str)>;
impl Session {
    fn collect<'a>(
        &self,
        repo: &str,
        batch: &[Blob<'a>],
        rules: &'a Rules,
        rows: &mut Rows<'a>,
    ) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let mut ids = Vec::new();
        for blob in batch {
            writeln!(ids, "{}", blob.id)?;
        }
        let output = self.run(git(repo).args(["cat-file", "--batch"]), ids, 60)?;
        let mut data = output.as_slice();
        for blob in batch {
            let bytes = blob.read(&mut data)?;
            let kinds = rules.select(blob.path).kinds(bytes);
            rows.extend(kinds.into_iter().map(|kind| (kind, blob.path)));
        }
        Ok(())
    }
}
fn publish(rows: &Rows) -> Result<()> {
    let path = variable("ORCH_LEGACY_MAP_OUT").map_or_else(
        || {
            PathBuf::from(variable("HOME").unwrap_or_default())
                .join(".claude/coordinator/legacy-map.tsv")
        },
        PathBuf::from,
    );
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut counts = BTreeMap::new();
    for &(kind, name) in rows {
        if name.contains(['\t', '\n']) {
            eprintln!(
                "legacy-map.sh: skipped '{}': a tab or newline in the name does not fit the TSV",
                name.escape_default()
            );
            continue;
        }
        writeln!(tmp, "{kind}\t{name}")?;
        *counts.entry(kind).or_insert(0) += 1;
    }
    tmp.persist(path).map_err(|e| e.error)?;
    for (kind, count) in counts {
        let width = if cfg!(target_os = "linux") { 7 } else { 4 };
        println!("{count:width$} {kind}");
    }
    Ok(())
}
