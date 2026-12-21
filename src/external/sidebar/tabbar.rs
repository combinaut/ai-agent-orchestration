use super::{Path, Session, Snapshot, io, publish};
use crate::{
    domain::agents::{Options, text},
    external::statusline::repository,
};
fn path_items(cwd: &str, home: &Path, o: &Options) -> Vec<String> {
    if cwd.is_empty() {
        return Vec::new();
    }
    let repo = repository(cwd, false);
    let label = match o.choice("path") {
        "Full" => Path::new(cwd).strip_prefix(home).map_or_else(
            |_| cwd.into(),
            |p| Path::new("~").join(p).display().to_string(),
        ),
        "Off" => String::new(),
        _ if repo.tree.is_empty() => repo.name,
        _ => repo.tree,
    };
    let mut items = vec![label];
    if o.on("branch") {
        items.push(repo.branch);
    }
    items
}
fn compose(data: &Snapshot, home: &Path, o: &Options) -> String {
    let cwd = data
        .panes
        .iter()
        .find(|p| p["focused"] == true)
        .map_or("", |p| match text(p, "foreground_cwd") {
            "" => text(p, "cwd"),
            v => v,
        });
    let mut items = path_items(cwd, home, o);
    if o.on("extras") {
        items.extend(data.panes.iter().map(|p| {
            text(&p["tokens"], "tabbar")
                .chars()
                .take(32)
                .collect::<String>()
        }));
    }
    items
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join(" · ")
}
impl Session {
    pub(super) fn tabbar(&self, data: &Snapshot, o: &Options) -> io::Result<()> {
        let parent = self.socket.parent().unwrap_or(Path::new(""));
        let suffix = if parent
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "sessions")
        {
            format!(
                "-{}",
                parent.file_name().unwrap_or_default().to_string_lossy()
            )
        } else {
            String::new()
        };
        let path = self
            .home
            .join(".claude")
            .join(format!("sidebar{suffix}.txt"));
        let line = compose(data, &self.home, o);
        if !path.exists() || publish::read(&path)?.trim_end() != line {
            publish::write(&path, &format!("{}\n", line.trim()))?;
        }
        Ok(())
    }
}
