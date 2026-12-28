use super::{
    Client, Error, Instant, Panes, Path, Result, Values, fs, io, orch_executable, pane,
    process::Runner, remove, save,
};
use crate::domain::agents::{self, Herdr, start::valid_pane};
use serde_json::Value;

pub(super) struct Session<'a> {
    client: Runner,
    values: &'a Values,
    home: &'a Path,
}
impl<'a> Session<'a> {
    pub(super) fn new(values: &'a Values, home: &'a Path, end: Instant) -> Result<Self> {
        let client = Runner::new(Client::new(values, None).bin, end)?;
        Ok(Self {
            client,
            values,
            home,
        })
    }
    pub(super) fn list(&self) -> Result<Vec<Value>> {
        let mut result = self.client.query(&["pane", "list"])?;
        let rows = result["panes"]
            .as_array_mut()
            .ok_or(agents::Error::Invalid("missing Herdr panes"))?;
        Ok(std::mem::take(rows))
    }
    fn stop(&self, id: &str) -> Result<()> {
        Ok(pane::close_question(
            &self.client,
            id,
            self.values,
            self.home,
        )?)
    }
    pub(super) fn close(&self, slug: &str) -> Result<()> {
        if let Some(id) = Panes(&self.list()?).exact(&format!("Q: {slug}")) {
            self.stop(id)?;
        }
        Ok(())
    }
    fn recover(&self, path: &Path, panes: &Panes<'_>) -> Result<()> {
        let text = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        if let Some(id) = text.split_whitespace().next().and_then(|s| panes.live(s)) {
            self.stop(id)?;
        }
        remove(path)?;
        Ok(())
    }
    pub(super) fn open(&self, path: &Path, slug: &str, input: &Path, caller: &str) -> Result<()> {
        if !input.try_exists()? {
            return Err(Error::Missing(input.into()));
        }
        if !input.is_file() {
            return Err(Error::NotFile(input.into()));
        }
        if fs::read_to_string(input)?.trim().is_empty() {
            return Err(Error::Empty(input.into()));
        }
        let title = format!("Q: {slug}");
        let opening = path.with_extension("opening");
        if std::path::absolute(input)?
            .parent()
            .map(Path::canonicalize)
            .transpose()?
            .as_deref()
            != path.parent()
            || input.file_name() != path.file_name()
        {
            return Err(Error::Canonical(path.into()));
        }
        let mut rows = self.list()?;
        if let Some(id) = Panes(&rows).exact(&title) {
            remove(&opening)?;
            self.replace_shell(path, id)?;
            let closed = id.to_owned();
            rows.retain(|row| row["pane_id"] != closed);
        }
        let panes = Panes(&rows);
        if opening.try_exists()? {
            self.recover(&opening, &panes)?;
            return self.split(path, &title, &Panes(&self.list()?), caller);
        }
        self.split(path, &title, &panes, caller)
    }
    fn replace_shell(&self, path: &Path, id: &str) -> Result<()> {
        match super::Document::acquire(path) {
            Ok(_lease) => self.stop(id),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Err(Error::Duplicate(id.into())),
            Err(e) => Err(e.into()),
        }
    }
    fn split(&self, path: &Path, title: &str, panes: &Panes<'_>, caller: &str) -> Result<()> {
        let asker = path.with_extension("asker-pane");
        let anchor = if let Some(id) = panes.live(caller) {
            save(&asker, id)?;
            id
        } else {
            remove(&asker)?;
            panes.fallback().ok_or(Error::Anchor)?
        };
        let exe = orch_executable()?;
        let command = shlex::try_join(["exec", utf8(&exe)?, "popup", "questions", utf8(path)?])
            .map_err(io::Error::other)?;
        let result =
            self.client
                .query(&["pane", "split", anchor, "--direction", "down", "--no-focus"])?;
        let id = result["pane"]["pane_id"]
            .as_str()
            .filter(|s| valid_pane(s))
            .ok_or(agents::Error::Invalid("missing split pane"))?;
        let marker = path.with_extension("opening");
        let launch = save(&marker, id)
            .map_err(Error::from)
            .and_then(|()| self.start(id, command, title));
        if launch.is_err() {
            self.stop(id)?;
        }
        remove(&marker)?;
        launch
    }
    fn start(&self, id: &str, command: String, title: &str) -> Result<()> {
        self.client
            .run(&["pane".into(), "run".into(), id.into(), command])?;
        self.client
            .run(&["pane".into(), "rename".into(), id.into(), title.into()])?;
        Ok(())
    }
}
fn utf8(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}
