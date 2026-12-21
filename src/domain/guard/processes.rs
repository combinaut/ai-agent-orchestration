use super::{
    Denial, base,
    reasons::BROAD_KILL,
    shell::{self, End, Stage},
};
use crate::domain::guard::patterns;
use std::collections::HashSet;

pub(super) fn direct(w: &[&str]) -> Denial {
    let (exe, args) = w.split_first()?;
    match base(exe) {
        "pkill" => Some(BROAD_KILL.into()),
        "killall" if args.iter().any(|a| broad_name(a)) => Some(super::reasons::KILLALL.into()),
        _ => None,
    }
}
fn broad_name(a: &str) -> bool {
    if a.starts_with('-') {
        return !a.starts_with("--") && a.contains('m');
    }
    protected(a) || patterns::VITE.is_match(a)
}
fn protected(a: &str) -> bool {
    patterns::PROTECTED.is_match(&a.replace(['[', ']'], ""))
}
fn ps(args: &[String]) -> bool {
    let mut limited = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let flag = a.split('=').next().unwrap_or_default();
        match flag {
            "-p" | "--pid" | "p" | "-q" | "--quick-pid" => {
                limited = true;
                let _ = (a == flag).then(|| it.next());
            }
            "-o" | "-O" | "o" | "O" | "--format" => {
                let _ = (a == flag).then(|| it.next());
            }
            _ if flag.starts_with("-p") || flag.starts_with("-q") => limited = true,
            "-f" | "-F" | "-l" | "-j" | "-w" | "-ww" | "w" | "ww" | "h" | "-h" | "--no-headers"
            | "l" | "j" | "u" | "v" | "-c" => {}
            _ => return true,
        }
    }
    !limited
}
#[derive(Default)]
struct Listing {
    full: bool,
    named: bool,
    protected: bool,
}
#[derive(Default)]
struct Flow {
    listing: Listing,
    kill: bool,
    all: bool,
    refs: HashSet<String>,
    vars: Vec<String>,
}
impl Flow {
    fn inspect(&mut self, s: &Stage, depth: u8, xargs: bool) {
        self.listing.protected |= s.args.iter().any(|a| protected(a));
        let args = s.args.get(1..).unwrap_or_default();
        match s.name() {
            "pgrep" => self.pgrep(args),
            "ps" => self.listing.named |= ps(args),
            "kill" => self.targets(
                args,
                xargs || s.xargs && !s.redirects.iter().any(|(op, _)| op.starts_with('<')),
            ),
            _ => {}
        }
        self.vars.extend(s.assign.iter().cloned());
        if depth >= 3 {
            return;
        }
        if let Some(code) = &s.printed_input
            && s.input()
        {
            self.include(&shell::command(code), depth + 1, false);
        }
        for sub in &s.subs {
            self.include(&shell::command(sub), depth + 1, false);
        }
        if let Some(text) = s.program() {
            let code = shell::command(&text);
            self.all |= s.wrapper.as_deref() != Some("builtin") && broad(&code, depth + 1);
            let mut inner = Self::default();
            inner.include(&code, depth + 1, s.xargs);
            self.kill |= inner.kill;
        }
    }
    fn include(&mut self, stages: &[Stage], depth: u8, xargs: bool) {
        for s in stages {
            self.inspect(s, depth, xargs);
        }
    }
    fn pgrep(&mut self, args: &[String]) {
        let flags = &args[..args.iter().position(|a| a == "--").unwrap_or(args.len())];
        let short = |c| {
            flags
                .iter()
                .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(c))
        };
        if short('F') || flags.iter().any(|a| a.starts_with("--pidfile")) {
            return;
        }
        self.listing.full |= short('f') || flags.iter().any(|a| a == "--full");
        self.listing.named = true;
    }
    fn targets(&mut self, args: &[String], xargs: bool) {
        let skip = match args.first().map(String::as_str) {
            Some("-s" | "-n") => 2,
            Some(a) if a.starts_with('-') => 1,
            _ => 0,
        };
        self.kill |= xargs;
        for arg in args.iter().skip(skip).filter(|a| *a != "--") {
            self.all |= arg == "-1";
            self.kill |= !arg.chars().all(|c| c.is_ascii_digit());
            self.refs.extend(variables(arg));
        }
    }
    fn finish(&self, tainted: &mut HashSet<String>, simple: bool) -> bool {
        let feed = self.listing.full || self.listing.named && self.listing.protected;
        for var in &self.vars {
            let Some((name, value)) = var.split_once('=') else {
                continue;
            };
            if feed {
                tainted.insert(name.into());
            } else if simple && !variables(value).any(|v| tainted.contains(&v)) {
                tainted.remove(name);
            }
        }
        self.all || self.kill && (feed || !tainted.is_disjoint(&self.refs))
    }
}
fn variables(s: &str) -> impl Iterator<Item = String> + '_ {
    patterns::VARIABLE.captures_iter(s).map(|m| m[1].into())
}
pub(super) fn broad(stages: &[Stage], depth: u8) -> bool {
    let mut tainted = HashSet::new();
    let mut nesting = 0usize;
    let mut flow = Flow::default();
    let mut simple = true;
    for s in stages {
        flow.inspect(s, depth, false);
        if !boundary(s, &mut nesting, &mut simple) {
            continue;
        }
        if flow.finish(&mut tainted, simple) {
            return true;
        }
        simple = !matches!(s.end, End::And | End::Or);
        flow = Flow::default();
    }
    flow.finish(&mut tainted, simple)
}

fn boundary(s: &Stage, nesting: &mut usize, simple: &mut bool) -> bool {
    *nesting += usize::from(s.block);
    if matches!(s.name(), "done" | "fi" | "esac") || s.end == End::Close {
        *nesting = nesting.saturating_sub(1);
    }
    if *nesting == 0 && s.end != End::Close {
        *simple &= s.args.is_empty() && !matches!(s.end, End::Open | End::Pipe | End::PipeBoth);
    }
    *nesting += usize::from(s.end == End::Open);
    *nesting == 0 && !matches!(s.end, End::Close | End::Pipe | End::PipeBoth)
}

#[test]
fn group_boundaries() {
    let mut nesting = 0;
    let mut simple = true;
    let stages = shell::command("(ids=42; echo ok)");
    assert!(!boundary(&stages[0], &mut nesting, &mut simple));
    assert_eq!(nesting, 1);
    assert!(!simple);
    simple = true;
    assert!(!boundary(&stages[1], &mut nesting, &mut simple));
    assert!(!boundary(&stages[2], &mut nesting, &mut simple));
    assert_eq!(nesting, 0);
    assert!(simple);
    assert!(boundary(&stages[3], &mut nesting, &mut simple));
}
