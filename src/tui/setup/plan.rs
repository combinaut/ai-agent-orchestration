use super::Action;
use std::path::Path;

pub(super) struct Group {
    pub title: &'static str,
    pub rows: Vec<(usize, String)>,
    pub open: bool,
    pub new: usize,
}

fn file(p: &Path) -> &'static str {
    if p.ends_with("herdr/config.toml")
        || p.ends_with("bin/herdr")
        || p.ends_with("HerdrSidebarIcons-Regular.ttf")
    {
        return "Herdr";
    }
    if p.ends_with("settings.json") || p.ends_with("hooks.json") {
        return "Hooks";
    }
    if p.ends_with(".registered-revision")
        || p.extension()
            .is_some_and(|s| s == "plist" || s == "timer" || s == "service")
    {
        return "Watchers";
    }
    if p.ends_with("settings.toml") {
        return "Settings";
    }
    "Skills and files"
}

fn group(a: &Action) -> &'static str {
    match a {
        Action::Clone(_) | Action::Update(_) => "Get the kit",
        Action::CopyState(_) | Action::Activate(_) | Action::Relocate(..) => {
            "Move orchestration data"
        }
        Action::Directory(_) => "Folders",
        Action::Merge(..) => "Hooks",
        Action::Register(_) | Action::Restart(_) | Action::Stop(_) => "Watchers",
        Action::Plugin(_)
        | Action::UnlinkPlugin(_)
        | Action::RetireRadar
        | Action::StartSidebar => "Herdr",
        Action::Write(p) | Action::Backup(p) | Action::Remove(p) => file(p),
        _ => "Skills and files",
    }
}

pub(super) fn groups(actions: &[Action]) -> Vec<Group> {
    let mut result: Vec<Group> = vec![];
    for (i, a) in actions.iter().enumerate() {
        let title = group(a);
        let new = usize::from(matches!(
            a,
            Action::Clone(_)
                | Action::Directory(_)
                | Action::Link(..)
                | Action::Register(_)
                | Action::Plugin(_)
        ));
        let row = (i, a.to_string().replace('\t', "  "));
        if let Some(g) = result.iter_mut().find(|g| g.title == title) {
            g.rows.push(row);
            g.new += new;
        } else {
            result.push(Group {
                title,
                new,
                rows: vec![row],
                open: false,
            });
        }
    }
    result
}

impl Group {
    pub(super) fn progress(&self, index: usize) -> String {
        if let Some((_, text)) = self.rows.iter().find(|(n, _)| *n == index) {
            return format!("● {}   {text}", self.title);
        }
        let state = if self.rows.last().is_some_and(|(n, _)| *n < index) {
            "✓"
        } else {
            "○"
        };
        format!("{state} {}", self.title)
    }
}
