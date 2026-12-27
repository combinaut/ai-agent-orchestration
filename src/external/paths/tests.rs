use std::ffi::OsString;
use std::path::Path;

use super::{MissingHome, Paths};

fn resolve(values: &[(&str, &str)]) -> Result<Paths, MissingHome> {
    Paths::resolve(|name| {
        values
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    })
}

#[test]
fn default_orchestration_layout() {
    let orch = resolve(&[("HOME", "/home/me")]).unwrap().orch;
    assert_eq!(orch.root(), Path::new("/home/me/.orch"));
    assert_eq!(orch.settings(), Path::new("/home/me/.orch/settings.toml"));
    assert_eq!(orch.heavy_slots(), Path::new("/home/me/.orch/state/slots"));
    assert_eq!(orch.setup(), Path::new("/home/me/.orch/setup"));
}

#[test]
fn default_job_layout() {
    let orch = resolve(&[("HOME", "/home/me")]).unwrap().orch;
    assert_eq!(
        orch.state("watchers"),
        Path::new("/home/me/.orch/state/watchers")
    );
    assert_eq!(
        orch.logs("watchers"),
        Path::new("/home/me/.orch/logs/watchers")
    );
}

#[test]
fn default_claude_layout() {
    let claude = resolve(&[("HOME", "/home/me")]).unwrap().claude;
    assert_eq!(claude.root(), Path::new("/home/me/.claude"));
    assert_eq!(
        claude.settings(),
        Path::new("/home/me/.claude/settings.json")
    );
    assert_eq!(claude.sessions(), Path::new("/home/me/.claude/sessions"));
}

#[test]
fn orch_home_moves_orchestration_defaults() {
    let paths = resolve(&[("HOME", "/home/me"), ("ORCH_HOME", "/custom/orch")]).unwrap();
    assert_eq!(paths.orch.root(), Path::new("/custom/orch"));
    assert_eq!(
        paths.orch.settings(),
        Path::new("/custom/orch/settings.toml")
    );
    assert_eq!(
        paths.orch.heavy_slots(),
        Path::new("/custom/orch/state/slots")
    );
    assert_eq!(paths.claude.root(), Path::new("/home/me/.claude"));
}

#[test]
fn explicit_config_overrides_orch_home_default() {
    let paths = resolve(&[
        ("HOME", "/home/me"),
        ("ORCH_HOME", "/custom/orch"),
        ("ORCH_CONFIG", "relative/settings.toml"),
    ])
    .unwrap();
    assert_eq!(paths.orch.settings(), Path::new("relative/settings.toml"));
    assert_eq!(
        paths.orch.heavy_slots(),
        Path::new("/custom/orch/state/slots")
    );
}

#[test]
fn explicit_slots_dir_overrides_orch_home_default() {
    let paths = resolve(&[
        ("HOME", "/home/me"),
        ("ORCH_HOME", "/custom/orch"),
        ("ORCH_HEAVY_SLOTS_DIR", "/shared/slots"),
    ])
    .unwrap();
    assert_eq!(paths.orch.heavy_slots(), Path::new("/shared/slots"));
    assert_eq!(
        paths.orch.settings(),
        Path::new("/custom/orch/settings.toml")
    );
}

#[test]
fn empty_overrides_use_defaults() {
    let orch = resolve(&[
        ("HOME", "/home/me"),
        ("ORCH_HOME", ""),
        ("ORCH_CONFIG", ""),
        ("ORCH_HEAVY_SLOTS_DIR", ""),
    ])
    .unwrap()
    .orch;
    assert_eq!(orch.root(), Path::new("/home/me/.orch"));
    assert_eq!(orch.settings(), Path::new("/home/me/.orch/settings.toml"));
    assert_eq!(orch.heavy_slots(), Path::new("/home/me/.orch/state/slots"));
}

#[test]
fn claude_paths_require_home_even_with_orch_home() {
    assert_eq!(resolve(&[]).unwrap_err(), MissingHome);
    assert_eq!(
        resolve(&[("ORCH_HOME", "/custom/orch")]).unwrap_err(),
        MissingHome
    );
    assert_eq!(resolve(&[("HOME", "")]).unwrap_err(), MissingHome);
}

#[cfg(unix)]
#[test]
fn paths_preserve_non_unicode_values() {
    use std::os::unix::ffi::OsStringExt;

    let config = OsString::from_vec(b"/custom/\xff.toml".to_vec());
    let paths = Paths::resolve(|name| match name {
        "HOME" => Some(OsString::from("/home/me")),
        "ORCH_CONFIG" => Some(config.clone()),
        _ => None,
    })
    .unwrap();
    assert_eq!(paths.orch.settings(), Path::new(&config));
}
