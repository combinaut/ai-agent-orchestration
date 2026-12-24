use super::{Action, Error, Session, Write, io};
pub(super) fn completed(out: &mut impl Write, a: &Action) -> io::Result<()> {
    let line = a.to_string();
    let (_, path) = line.split_once('\t').unwrap_or(("", &line));
    let verb = match a {
        Action::Activate(_) => "activated",
        Action::CopyState(_) => "copied state",
        Action::Clone(_) => "cloned",
        Action::Update(_) => "updated",
        Action::Directory(_) => "created",
        Action::Backup(_) => return Ok(()),
        Action::Link(..) | Action::Plugin(_) => "linked",
        Action::Write(_) => "wrote",
        Action::Merge(..) => "added",
        Action::Relocate(..) | Action::Move(..) => "moved",
        Action::Remove(_) => "removed stale",
        Action::Register(_) => "registered",
        Action::Stop(_) => "stopped",
        Action::Restart(_) => "restarted",
        Action::InstallHerdrHook(_) => "installed",
        Action::StartSidebar => "started",
        Action::RetireRadar | Action::UnlinkPlugin(_) => "unlinked",
        Action::Refuse(_) => "refused",
    };
    writeln!(out, "{verb:<15} {}", path.replace('\t', " -> "))
}

pub(super) fn notices(
    session: &Session,
    out: &mut impl Write,
    verified: bool,
) -> Result<(), Error> {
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
    if verified {
        for name in ["orch guard", "orch guard --agy"] {
            writeln!(out, "{name} denies a forbidden command")?;
        }
    }
    Ok(())
}

pub(super) fn backup(
    out: &mut impl Write,
    path: &std::path::Path,
    dest: &std::path::Path,
) -> io::Result<()> {
    writeln!(
        out,
        "backed up       {} -> {}",
        path.display(),
        dest.display()
    )
}
