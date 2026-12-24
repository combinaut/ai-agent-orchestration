use super::{Error, Facts, Path, Record};

impl Record {
    pub(super) fn register(&mut self, f: &Facts, p: &Path) -> Result<(), Error> {
        let name = p
            .file_name()
            .ok_or_else(|| Error::Probe("Missing unit name".into()))?;
        let installed = f.units.service_dir.join(name);
        let unit = if f.layout.system == crate::domain::setup::System::Mac {
            &installed
        } else {
            p
        };
        self.services.insert(unit.canonicalize()?);
        Ok(())
    }

    pub(in crate::external::setup) fn removed(
        &mut self,
        f: &Facts,
        path: &Path,
    ) -> Result<(), Error> {
        if !f.units.services.contains_key(path) {
            return Ok(());
        }
        let Some(name) = path.file_name() else {
            return Ok(());
        };
        self.services.retain(|unit| unit.file_name() != Some(name));
        self.files
            .remove(&f.units.service_dir.canonicalize()?.join(name));
        self.save(f)
    }
}
