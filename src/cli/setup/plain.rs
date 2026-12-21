use super::{Action, Error, Session, Write, io};
use crate::domain::setup::{Checkout, Entry, Facts, stages, targets};

mod progress;
use crate::external::setup::ApplyEvent;
use progress::{Progress, STEPS};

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
    if facts.integration.chrome.is_none() {
        writeln!(
            out,
            "{:<15} Chrome PR tabs host (no Chrome profile)",
            "skipped"
        )?;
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
        Action::Backup(_) => return Ok(()),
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
    let mut linked = 0;
    let mut backups = 0;
    let result = session.apply(&session.config, |_, action, event| {
        match event {
            ApplyEvent::Start => progress.advance(&mut out)?,
            ApplyEvent::Done => {
                linked += usize::from(matches!(action, Action::Link(..) | Action::Register(_)));
                completed(&mut out, action)?;
            }
            ApplyEvent::Backup(path, dest) => {
                backups += 1;
                writeln!(
                    out,
                    "{:<15} {} -> {}",
                    "backed up",
                    path.display(),
                    dest.display()
                )?;
            }
            ApplyEvent::Failed(reason) => {
                progress.failed = true;
                writeln!(out, "failed          {reason}")?;
            }
            ApplyEvent::Notice(note) => writeln!(out, "{:<15} {note}", "note")?,
            ApplyEvent::Skipped => (),
        }
        Ok(())
    });
    if end_progress(&mut progress, &result, &mut out)? {
        finish(session, &mut out, linked, backups, result)
    } else {
        result
    }
}
fn end_progress(
    progress: &mut Progress,
    result: &Result<(), Error>,
    out: &mut impl Write,
) -> Result<bool, Error> {
    let finished = matches!(result, Ok(()) | Err(Error::Services(_)));
    if finished {
        progress.advance(out)?;
    }
    if progress.enabled {
        let state = if finished && !progress.failed {
            "done"
        } else {
            "failed"
        };
        writeln!(out, "@step {state} {}", STEPS[progress.step])?;
    }
    Ok(finished)
}

fn notices(session: &Session, out: &mut impl Write) -> Result<(), Error> {
    let facts = &session.facts;
    if facts.integration.font.is_some() {
        writeln!(
            out,
            "{:<15} Restart your terminal and Herdr to load Herdr Sidebar Icons.",
            "note"
        )?;
    }
    for (label, hint) in crate::external::setup::hints(facts) {
        writeln!(out, "{label:<15} {hint}")?;
    }
    let missing = session.missing_keys()?;
    if !missing.is_empty() {
        writeln!(
            out,
            "{:<15} {}: {missing}",
            "fill in",
            facts.settings.path.display()
        )?;
    }
    writeln!(
        out,
        "{:<15} per repo in .orchestration.toml (committed) and .orchestration.local.toml (git-ignored); see {}/docs/settings.md",
        "repo settings",
        facts.layout.repo.display()
    )?;
    guards(session, out)
}
fn guards(session: &Session, out: &mut impl Write) -> Result<(), Error> {
    for link in session.guard_links()? {
        writeln!(
            out,
            "{:<15} {link} (link only, untested whether it denies a forbidden command)",
            "verified"
        )?;
    }
    Ok(())
}
fn finish(
    session: &Session,
    out: &mut impl Write,
    linked: usize,
    backups: usize,
    result: Result<(), Error>,
) -> Result<(), Error> {
    let facts = &session.facts;
    if !facts.links_only {
        notices(session, out)?;
    }
    let state = if result.is_ok() { "Done" } else { "Failed" };
    let (ok, skipped) = summary(facts, out)?;
    let end = if facts.links_only {
        "; settings and services were not touched."
    } else {
        "."
    };
    writeln!(
        out,
        "{state}: {linked} linked, {ok} already linked, {backups} backed up, {skipped} skipped{end}"
    )?;
    result
}
