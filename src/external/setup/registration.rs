use crate::domain::setup::pr_tabs::Registration;
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

pub(crate) fn register(plan: &Registration) -> io::Result<()> {
    let mut manifest = serde_json::to_vec_pretty(&plan.contents)?;
    manifest.push(b'\n');
    write(&plan.launcher, plan.script.as_bytes(), 0o755)?;
    write(&plan.manifest, &manifest, 0o644)
}

fn write(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("installation destination has no parent"))?;
    fs::create_dir_all(dir)?;
    let permissions = fs::Permissions::from_mode(mode);
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        let file = fs::File::open(path)?;
        let mut existing = Vec::new();
        (&file)
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut existing)?;
        if existing == bytes {
            return file.set_permissions(permissions);
        }
    }
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().set_permissions(permissions)?;
    file.persist(path)?;
    Ok(())
}

pub(crate) fn host_path(path: &str) -> String {
    let Some(gh) = which::which("gh").ok() else {
        return path.into();
    };
    let Some(dir) = gh.parent().and_then(Path::to_str) else {
        return path.into();
    };
    if dir.contains(':') || path.split(':').next() == Some(dir) {
        return path.into();
    }
    format!("{dir}:{path}")
}

fn installed_path(launcher: &Path, path: &str) -> Option<String> {
    let script = super::read(launcher).ok()?;
    let line = script
        .lines()
        .find_map(|line| line.strip_prefix("export PATH="))?;
    let words = shell_words::split(line).ok()?;
    let [installed] = words.as_slice() else {
        return None;
    };
    if installed == path {
        return Some(installed.clone());
    }
    let (dir, rest) = installed.split_once(':')?;
    if rest != path || !Path::new(dir).is_absolute() {
        return None;
    }
    which::which(Path::new(dir).join("gh")).ok()?;
    Some(installed.clone())
}

pub(super) fn configure(
    integration: &mut super::Integration,
    layout: &super::Layout,
    config: &Path,
    text: &str,
) -> Result<(), super::Error> {
    use crate::domain::settings::{Layer, exports, resolve};
    let Some(profile) = &integration.chrome else {
        return Ok(());
    };
    let home = layout.home.to_string_lossy();
    let layer = Layer::parse("settings".into(), text, &home, &mut vec![])?;
    let values = resolve(&home, &exports(super::variable), &layer);
    let launcher = layout.orch.join("state/pr-tabs/pr-tabs-host");
    let path = &values["ORCH_PATH"];
    let host_path = installed_path(&launcher, path).unwrap_or_else(|| host_path(path));
    integration.host_needs_mode = launcher
        .symlink_metadata()
        .is_ok_and(|meta| meta.permissions().mode() & 0o100 == 0);
    integration.host = Some(
        Registration::plan(
            profile,
            launcher,
            &super::service_home::executable()?,
            &host_path,
            Some(config),
        )
        .and_then(|plan| plan.with_home(&layout.orch))
        .map_err(|reason| super::Error::Refused(reason.into()))?,
    );
    Ok(())
}
pub(super) fn inspect(
    integration: &mut super::Integration,
    layout: &super::Layout,
    settings: &super::Settings,
) -> Result<(), super::Error> {
    if integration.chrome.is_some() {
        let text = if settings.path.is_file() {
            super::read(&settings.path)?
        } else {
            String::new()
        };
        let text = crate::domain::setup::config::global(&settings.path, &text)?;
        configure(integration, layout, &settings.path, &text)?;
    }
    Ok(())
}
