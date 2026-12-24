use super::{PathBuf, Session, env, io, json, publish};
use crate::{domain::agents::Options, tui::sidebar};
impl Session {
    pub(crate) fn configure(&self) -> io::Result<()> {
        let groups = match self.apply(0)? {
            Some(g) => g,
            None => self.load()?.1,
        };
        self.write_config(&groups)
    }
    pub(super) fn write_config(&self, groups: &super::Groups) -> io::Result<()> {
        let root =
            env::var_os("XDG_CONFIG_HOME").map_or_else(|| self.home.join(".config"), PathBuf::from);
        let file = root.join("herdr/config.toml");
        self.replace_config(&file, groups)
            .map_err(|e| io::Error::other(format!("{}: {e}", file.display())))
    }

    fn replace_config(&self, file: &super::Path, groups: &super::Groups) -> io::Result<()> {
        let path = if file.is_symlink() || file.exists() {
            file.canonicalize()?
        } else {
            file.to_owned()
        };
        let old = publish::optional(&path)?;
        let new = sidebar::render(&old, &Options::new(groups, "Text"))?;
        if old == new {
            return Ok(());
        }
        let staged = publish::stage(&path, &new)?;
        if path.exists() {
            staged
                .as_file()
                .set_permissions(path.metadata()?.permissions())?;
        }
        if publish::optional(&path)? != old {
            return Err(io::Error::other("Herdr configuration changed. Retry."));
        }
        staged.persist(path)?;
        self.call("server.reload_config", &json!({}))?;
        Ok(())
    }
}
