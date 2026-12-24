use super::{Action, Error, Session, Write, io};
use crate::domain::setup::{Checkout, Entry, Facts, ordered, stages};

mod progress;
mod services;
mod totals;
use crate::external::setup::ApplyEvent;
use progress::{Progress, STEPS};

fn summary(facts: &Facts, out: &mut impl Write) -> io::Result<(usize, usize)> {
    let mut current = 0;

    if facts.checkout == Checkout::Current {
        writeln!(out, "{:<15} {}", "up to date", facts.layout.repo.display())?;
    }
    for (p, to) in ordered(&facts.layout, &facts.inventory) {
        if facts.skill_collision(&p) {
            writeln!(out, "{:<15} {}", "collision", p.display())?;
        } else if matches!(facts.entries.get(&p),Some(Entry::Link{target,..}) if *target==to) {
            writeln!(out, "{:<15} {}", "already linked", p.display())?;
            current += 1;
        }
    }
    current += totals::unchanged(facts, out)?;
    let notices = facts.rule_notices();
    for note in &notices.skipped {
        writeln!(out, "skipped         {note}")?;
    }
    for note in notices.warnings {
        writeln!(out, "warning         {note}")?;
    }
    if facts.links_only {
        return Ok((current, notices.skipped.len()));
    }
    Ok((current, notices.skipped.len() + notes(facts, out)?))
}
fn notes(facts: &Facts, out: &mut impl Write) -> io::Result<usize> {
    let mut skipped = services::guidance(facts, out)?;
    if facts.units.home_mismatch() {
        skipped += 1;
    }
    if !facts.settings.herdr {
        writeln!(out, "{:<15} env step (available: herdr)", "skipped")?;
        skipped += 1;
    }
    if !facts.units.home_mismatch() && !facts.settings.services_enabled() {
        writeln!(
            out,
            "{:<15} watcher services (set watchers.service = true in {} to install them)",
            "skipped",
            facts.settings.path.display()
        )?;
        skipped += 1;
    }
    if facts.units.migration_pending {
        migration(facts, out)?;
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

fn migration(facts: &Facts, out: &mut impl Write) -> io::Result<()> {
    for label in &facts.units.legacy_jobs {
        writeln!(
            out,
            "Run launchctl bootout {label}, set watchers.service = true in {} and rerun orch setup",
            facts.settings.path.display()
        )?;
    }
    writeln!(
        out,
        "MIGRATE WATCHERS: legacy jobs are loaded. Finish migration before registering watcher services."
    )?;
    Ok(())
}

mod messages;
use messages::{completed, notices};
pub(super) fn run(session: &Session) -> Result<(), Error> {
    let mut out = io::stdout().lock();
    let facts = &session.facts;
    if crate::external::setup::relocating(facts) {
        writeln!(out, "Backup: {}", session.backup.display())?;
    }
    services::installation_notice(facts, &mut out)?;
    let mut progress = Progress::begin(facts, &mut out)?;
    let mut linked = 0;
    let mut backups = 0;
    let result = session.apply(&session.config, |_, action, event| {
        match event {
            ApplyEvent::Start => progress.advance(&mut out)?,
            ApplyEvent::Done => {
                linked += usize::from(totals::linked(facts, action));
                completed(&mut out, action)?;
            }
            ApplyEvent::Backup(path, dest) => {
                backups += 1;
                messages::backup(&mut out, path, dest)?;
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

fn finish(
    session: &Session,
    out: &mut impl Write,
    linked: usize,
    backups: usize,
    result: Result<(), Error>,
) -> Result<(), Error> {
    let facts = &session.facts;
    if !facts.links_only {
        notices(session, out, result.is_ok())?;
        if result.is_ok()
            && let Some(hint) = crate::external::setup::chrome::guide(facts)
        {
            writeln!(out, "{hint}")?;
        }
    }
    if crate::external::setup::relocating(facts) {
        writeln!(out, "Backup: {}", session.backup.display())?;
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
