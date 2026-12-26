mod branch;
use super::{
    Denial, Facts, attribution, path,
    reasons::{BIG_REPO, BIG_REPO_BATCH, PUSH},
};
use crate::domain::guard::patterns;
use std::path::{Path, PathBuf};

pub(super) use branch::Branch;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Switch,
    Push,
    Step,
}

impl Action {
    pub(super) fn direct(args: &[String]) -> Option<Self> {
        let [git, action, ..] = args else { return None };
        match (git.as_str(), action.as_str()) {
            ("git", "switch" | "checkout") => Some(Self::Switch),
            ("git", "push") => Some(Self::Push),
            ("git", "commit" | "status" | "add" | "rebase" | "merge" | "pull" | "fetch") => {
                Some(Self::Step)
            }
            _ => None,
        }
    }
}

pub(super) struct Repo<'a> {
    pub(super) f: &'a dyn Facts,
    pub(super) cwd: PathBuf,
    opts: Vec<&'a str>,
    selected: Option<String>,
    created: bool,
    pub(super) identity: Vec<&'a str>,
}
pub(super) fn check(
    f: &dyn Facts,
    cwd: &Path,
    args: &[&str],
    raw: &str,
    sequence: &mut super::Sequence<'_>,
    direct: bool,
) -> Denial {
    let mut r = Repo::new(f, cwd);
    let mut words = args.iter().copied().peekable();
    while let Some(flag) = words.next_if(|a| a.starts_with('-')) {
        r.option(flag, &mut words);
    }
    let args: Vec<_> = words.collect();
    let same_dir = r.cwd == cwd || f.directory(&r.cwd).as_deref() == Some(cwd);

    match args.as_slice() {
        ["checkout", "--", ..] => None,
        ["checkout", tree, path] if !tree.starts_with('-') && !path.starts_with('-') => None,
        ["checkout" | "switch", ..] if same_dir => {
            sequence.branch = r.switch(&args, &sequence.branch, direct);
            None
        }
        ["symbolic-ref", "HEAD", _, ..] if same_dir => {
            sequence.branch = Branch::Unknown;
            None
        }
        ["push", rest @ ..] => {
            let uncertain = same_dir && r.select(&sequence.branch, direct);
            r.push(rest, uncertain).then(|| PUSH.into())
        }
        ["commit", ..] => attribution::message(f, &r.cwd, &args, raw),
        ["stash", rest @ ..] if !matches!(rest.first(), Some(&"list" | &"show")) && r.shared() => {
            Some(super::reasons::STASH.into())
        }
        ["fetch" | "pull", rest @ ..] if shallow(rest) && r.shared() => {
            Some(super::reasons::SHALLOW.into())
        }
        ["grep", ..] => r.broad(BIG_REPO),
        ["cat-file", rest @ ..] if batch(rest, raw, &sequence.pipe) => r.broad(BIG_REPO_BATCH),
        _ => None,
    }
}
fn shallow(args: &[&str]) -> bool {
    args.iter().any(|a| patterns::SHALLOW.is_match(a))
}
fn batch(args: &[&str], raw: &str, pipe: &[Vec<&str>]) -> bool {
    let flags: Vec<_> = args
        .iter()
        .map(|s| s.split('=').next().unwrap_or_default())
        .collect();
    let all = pipe.iter().any(|p| {
        p.contains(&"ls-files")
            || p.contains(&"rev-list") && p.iter().any(|s| s.starts_with("--objects"))
            || p.contains(&"ls-tree") && p.iter().any(|s| patterns::RECURSIVE.is_match(s))
    });
    let substitution = patterns::TREE_INPUT.is_match(raw);
    flags.contains(&"--batch-all-objects")
        || (flags.contains(&"--batch") || flags.contains(&"--batch-check")) && (all || substitution)
}
impl<'a> Repo<'a> {
    fn new(f: &'a dyn Facts, cwd: &Path) -> Self {
        Self {
            f,
            cwd: cwd.into(),
            opts: vec![],
            selected: None,
            created: false,
            identity: vec![],
        }
    }

    fn option(&mut self, flag: &'a str, words: &mut impl Iterator<Item = &'a str>) {
        let before = self.identity.len();
        match flag {
            "-C" => self.cwd = path(self.f, &self.cwd, words.next().unwrap_or_default()),
            "-c" => self.opts.extend([flag, words.next().unwrap_or_default()]),
            "--git-dir" | "--work-tree" => self
                .identity
                .extend([flag, words.next().unwrap_or_default()]),
            _ if flag.starts_with("-C") => self.cwd.push(&flag[2..]),
            _ if flag == "--bare"
                || flag.starts_with("--git-dir=")
                || flag.starts_with("--work-tree=") =>
            {
                self.identity.push(flag);
            }
            _ => {}
        }
        self.opts.extend_from_slice(&self.identity[before..]);
    }
    pub(super) fn read(&self, args: &[&str]) -> String {
        self.f.git(&self.cwd, &self.opts, args)
    }
    fn shared(&self) -> bool {
        let dir = self.read(&["rev-parse", "--absolute-git-dir"]);
        let common = self.cwd.join(self.read(&["rev-parse", "--git-common-dir"]));
        !dir.is_empty()
            && (self.f.directory(Path::new(&dir)) != self.f.directory(&common)
                || self.f.directory(&common.join("worktrees")).is_some())
    }
    fn push(&self, args: &[&str], switched: bool) -> bool {
        let mut words = args.iter().copied();
        let mut remote = String::new();
        let mut specs = vec![];
        let mut bulk = false;
        while let Some(a) = words.next() {
            match a {
                "--repo" => remote = words.next().unwrap_or_default().into(),
                "-o" | "--push-option" | "--receive-pack" | "--exec" => {
                    words.next();
                }
                "--all" | "--mirror" => bulk = true,
                _ if a.starts_with("--repo=") => remote = a[7..].into(),
                _ if !a.starts_with('-') => specs.push(a),
                _ => {}
            }
        }
        if remote.is_empty() && !specs.is_empty() {
            remote = specs.remove(0).into();
        }
        if remote.is_empty() {
            remote = self.default_remote();
        }
        let url = self
            .f
            .git(&self.cwd, &self.identity, &["remote", "get-url", &remote]);
        let url = if url.is_empty() { &remote } else { &url };
        if patterns::WIKI.is_match(url) {
            return false;
        }
        bulk || specs.iter().any(|s| protected(s))
            || specs.is_empty() && (self.implicit(&remote) || switched)
            || specs.iter().any(|s| matches!(*s, "HEAD" | "@"))
                && (protected(&self.branch()) || switched)
    }
}
fn protected(spec: &str) -> bool {
    let s = spec.trim_start_matches('+');
    let dest = s
        .split_once(':')
        .map_or(s, |(_, d)| d)
        .trim_start_matches('+');
    let name = dest.strip_prefix("refs/heads/").unwrap_or(dest);
    s == ":" || glob::Pattern::new(name).is_ok_and(|p| p.matches("main") || p.matches("master"))
}

#[test]
fn repository_options() {
    let mut repo = Repo::new(&super::tests::FIXTURE, Path::new("/"));
    let mut words = ["/root"].into_iter();
    for flag in ["--bare", "--other", "--work-tree"] {
        repo.option(flag, &mut words);
    }
    assert_eq!(repo.opts, ["--bare", "--work-tree", "/root"]);
    assert_eq!(repo.identity, repo.opts);
    assert!(!batch(&["--batch"], "", &[vec!["git", "rev-list", "HEAD"]]));
    assert!(!batch(&["--batch"], "", &[vec!["git", "ls-tree", "HEAD"]]));
}
