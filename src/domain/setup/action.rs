use std::{fmt, path::PathBuf};

use super::hooks;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Clone(PathBuf),
    Update(PathBuf),
    Directory(PathBuf),
    Link(PathBuf, PathBuf),
    Backup(PathBuf),
    Activate(PathBuf),
    CopyState(PathBuf),
    Relocate(PathBuf, PathBuf),
    Move(PathBuf, PathBuf),
    Remove(PathBuf),
    Write(PathBuf),
    Merge(PathBuf, hooks::Change),
    Plugin(PathBuf),
    UnlinkPlugin(String),
    RetireRadar,
    StartSidebar,
    InstallHerdrClaude,
    Register(PathBuf),
    Restart(PathBuf),
    Stop(PathBuf),
    Refuse(String),
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, path) = match self {
            Self::Clone(p) => ("clone", p),
            Self::Update(p) => ("update", p),
            Self::Activate(p) => ("activate", p),
            Self::CopyState(p) => ("copy-state", p),
            Self::Directory(p) => ("mkdir", p),
            Self::Backup(p) => ("backup", p),
            Self::Remove(p) => ("remove", p),
            Self::Write(p) => ("write", p),
            Self::UnlinkPlugin(id) => return write!(f, "unlink-plugin\t{id}"),
            Self::Plugin(p) => ("link-plugin", p),
            Self::InstallHerdrClaude => return f.write_str("install\tHerdr Claude integration"),
            Self::StartSidebar => return f.write_str("start-plugin\tcombinaut.agents"),
            Self::RetireRadar => {
                return f.write_str("unlink-plugin-after-sidebar-start\thhdebb.herdr-radar");
            }
            Self::Register(p) => ("register", p),
            Self::Restart(p) => ("restart", p),
            Self::Stop(p) => ("stop", p),
            Self::Link(p, to) => return write!(f, "link\t{}\t{}", p.display(), to.display()),
            Self::Relocate(p, to) => {
                return write!(f, "relocate\t{}\t{}", p.display(), to.display());
            }
            Self::Move(p, to) => return write!(f, "move\t{}\t{}", p.display(), to.display()),
            Self::Merge(p, change) => return write!(f, "merge\t{}\t{change}", p.display()),
            Self::Refuse(reason) => return write!(f, "refuse\t{reason}"),
        };
        write!(f, "{name}\t{}", path.display())
    }
}
