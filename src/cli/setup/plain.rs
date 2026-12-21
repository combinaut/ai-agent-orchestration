use super::{Action, Error, Session, Write, io};
use crate::domain::setup::{Checkout, Entry, Facts, stages, targets};

const STEPS: [&str; 5] = [
    "Link shared files",
    "Update settings",
    "Set up the environment",
    "Set up background services",
    "Update agent rules",
];

struct Progress {
    enabled: bool,
    step: usize,
    remaining: usize,
    sizes: [usize; 5],
}

impl Progress {
    fn begin(facts: &Facts, out: &mut impl Write) -> Result<Self, Error> {
        let enabled =
            !facts.links_only && std::env::var("ORCH_INSTALL_PROGRESS").as_deref() == Ok("1");
        let sizes = stages(facts).map(|v| v.len());
        if enabled {
            for name in STEPS {
                writeln!(out, "@step plan {name}")?;
            }
            writeln!(out, "@step running {}", STEPS[0])?;
        }
        Ok(Self {
            enabled,
            step: 0,
            remaining: sizes[0],
            sizes,
        })
    }
    fn advance(&mut self, out: &mut impl Write) -> io::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        while self.remaining == 0 && self.step + 1 < STEPS.len() {
            writeln!(out, "@step done {}", STEPS[self.step])?;
            self.step += 1;
            self.remaining = self.sizes[self.step];
            writeln!(out, "@step running {}", STEPS[self.step])?;
        }
        self.remaining = self.remaining.saturating_sub(1);
        Ok(())
    }
}

fn summary(facts: &Facts, out: &mut impl Write) -> io::Result<(usize, usize)> {
    let mut current = 0;

    if facts.checkout == Checkout::Current {
        writeln!(out, "{:<15} {}", "up to date", facts.layout.repo.display())?;
    }
    for (p, to) in targets(&facts.layout, &facts.inventory) {
        if matches!(facts.entries.get(&p),Some(Entry::Link{target,..}) if *target==to) {
            writeln!(out, "{:<15} {}", "already linked", p.display())?;
            current += 1;
        }
    }
    if facts.links_only {
        return Ok((current, 0));
    }
    Ok((current, notes(facts, out)?))
}
fn notes(facts: &Facts, out: &mut impl Write) -> io::Result<usize> {
    let mut skipped = 0;
    if !facts.settings.herdr {
        writeln!(out, "{:<15} env step (available: herdr)", "skipped")?;
        skipped += 1;
    }
    if !facts.settings.services {
        writeln!(
            out,
            "{:<15} watcher services (set ORCH_WATCHERS_SERVICE=\"1\" in {} to render them)",
            "skipped",
            facts.settings.path.display()
        )?;
        skipped += 1;
    }
    if facts.units.migration_pending {
        writeln!(
            out,
            "MIGRATE WATCHERS: legacy jobs are loaded. Finish migration before registering watcher services."
        )?;
        skipped += 1;
    }
    if facts.integration.font.is_some() {
        writeln!(
            out,
            "{:<15} Restart your terminal and Herdr to load Herdr Sidebar Icons.",
            "note"
        )?;
    }
    if facts.integration.chrome.is_none() {
        writeln!(out, "{:<15} Chrome PR tabs host (no Chrome profile)", "skipped")?;
        skipped += 1;
    }
    Ok(skipped)
}

fn completed(out: &mut impl Write, a: &Action) -> io::Result<()> {
    let line = a.to_string();
    let (_, path) = line.split_once('\t').unwrap_or(("", &line));
    let verb = match a {
        Action::Clone(_) => "cloned",
        Action::Update(_) => "updated",
        Action::Directory(_) => "created",
        Action::Backup(_) => "backed up",
        Action::Link(..) | Action::Plugin(_) => "linked",
        Action::Write(_) => "wrote",
        Action::Merge(..) => "added",
        Action::Move(..) => "moved",
        Action::Remove(_) => "removed stale",
        Action::Register(_) => "registered",
        Action::Stop(_) => "stopped",
        Action::Restart(_) => "restarted",
        Action::RetireRadar | Action::UnlinkPlugin(_) => "unlinked",
        Action::Refuse(_) => "refused",
    };
    writeln!(out, "{verb:<15} {}", path.replace('\t', " -> "))
}

pub(super) fn run(session: &Session) -> Result<(), Error> {
    let mut out = io::stdout().lock();
    let facts = &session.facts;
    let mut progress = Progress::begin(facts, &mut out)?;
    let actions = super::plan(facts);
    let result = session.apply(&session.config, |i, _| {
        if i > 0 {
            completed(&mut out, &actions[i - 1])?;
        }
        progress.advance(&mut out)?;
        Ok(())
    });
    if result.is_ok() {
        if let Some(last) = actions.last() {
            completed(&mut out, last)?;
        }
        progress.advance(&mut out)?;
    }
    if progress.enabled {
        let state = if result.is_ok() { "done" } else { "failed" };
        writeln!(out, "@step {state} {}", STEPS[progress.step])?;
    }
    result?;
    if !facts.links_only {
        for (label, hint) in crate::external::setup::hints(facts) {
            writeln!(out, "{label:<15} {hint}")?;
        }
        let missing = session.missing_keys()?;
        if !missing.is_empty() {
            writeln!(out, "{:<15} {}: {missing}", "fill in", facts.settings.path.display())?;
        }
        writeln!(out, "{:<15} per repo in .orchestration.toml (committed) and .orchestration.local.toml (git-ignored); see {}/docs/settings.md", "repo settings", facts.layout.repo.display())?;
        for link in session.guard_links()? {
            writeln!(out, "{:<15} {link} (link only, untested whether it denies a forbidden command)", "verified")?;
        }
    }
    finish(facts, &actions, &mut out)
}
fn finish(facts: &Facts, actions: &[Action], out: &mut impl Write) -> Result<(), Error> {
    let linked = actions
        .iter()
        .filter(|a| matches!(a, Action::Link(..) | Action::Register(_)))
        .count();
    let backups = actions
        .iter()
        .filter(|a| matches!(a, Action::Backup(_)))
        .count();
    let (ok, skipped) = summary(facts, out)?;
    let end = if facts.links_only {
        "; settings and services were not touched."
    } else {
        "."
    };
    writeln!(
        out,
        "Done: {linked} linked, {ok} already linked, {backups} backed up, {skipped} skipped{end}"
    )?;
    Ok(())
}
