use std::os::unix::fs::{PermissionsExt, symlink};

use tempfile::TempDir;

use super::*;

struct Home(TempDir);

impl Home {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(".claude")).unwrap();
        Self(home)
    }

    fn file(&self) -> PathBuf {
        self.0.path().join(".claude/orchestration.toml")
    }

    fn with(text: &str) -> Self {
        let home = Self::new();
        fs::write(home.file(), text).unwrap();
        home
    }

    fn load(&self, max: Option<&str>) -> Result<(Settings, Option<String>), SlotError> {
        let exported = Values {
            max: max.map(Into::into),
            ..Values::default()
        };
        resolve(
            self.0.path(),
            &self.file(),
            false,
            &self.0.path().join(".orch/state/slots"),
            exported,
        )
    }

    fn assert_refused(&self, problem: &str) {
        let message = format!(
            "heavy-slot: cannot load {}: {problem}",
            self.file().display()
        );
        let error = self.load(None).unwrap_err();
        assert_eq!(error.exit_code(), 78);
        assert!(error.to_string().starts_with(&message), "{error}");
        let (settings, warning) = self.load(Some("8")).unwrap();
        assert_eq!(settings.max, 8);
        assert_eq!(settings.dir, self.0.path().join(".orch/state/slots"));
        let warning = warning.unwrap();
        assert!(warning.starts_with(&message), "{warning}");
        assert!(warning.ends_with("; using defaults"), "{warning}");
    }
}

#[test]
fn file_sets_values() {
    let home = Home::with("[pr]\nother = 1\n[heavy_slots]\nmax = 3\ndir = \"~/slots\"\n");
    let (settings, warning) = home.load(None).unwrap();
    assert_eq!(settings.max, 3);
    assert_eq!(settings.dir, home.0.path().join("slots"));
    assert_eq!(warning, None);
}

#[test]
fn missing_file_means_defaults() {
    assert_eq!(Home::new().load(None).unwrap().0.max, 4);
}

#[test]
fn unusable_file_is_refused_or_warned_about() {
    Home::with("[heavy_slots]\ndir = \"/x\"\nif then\n").assert_refused("invalid TOML: ");
    Home::with("[heavy_slots]\nmaximum = 3\n").assert_refused("heavy_slots.maximum: unknown key");
    Home::with("[heavy_slots]\nmax = \"3\"\n")
        .assert_refused("heavy_slots.max: must be an integer");

    let unreadable = Home::with("");
    fs::set_permissions(unreadable.file(), PermissionsExt::from_mode(0o000)).unwrap();
    unreadable.assert_refused("not readable");

    let folder = Home::new();
    fs::create_dir(folder.file()).unwrap();
    folder.assert_refused("not a regular file");

    let dangling = Home::new();
    symlink("nowhere", dangling.file()).unwrap();
    dangling.assert_refused("not a regular file");

    let old = Home::new();
    fs::write(old.0.path().join(".claude/orchestration.env"), "").unwrap();
    old.assert_refused("missing; run orch setup to convert ");
}

#[test]
fn unsearchable_parent_is_not_a_missing_file() {
    let home = Home::new();
    let claude = home.0.path().join(".claude");
    fs::set_permissions(&claude, PermissionsExt::from_mode(0o000)).unwrap();
    let error = home.load(None).unwrap_err();
    fs::set_permissions(&claude, PermissionsExt::from_mode(0o700)).unwrap();
    assert!(
        error
            .to_string()
            .ends_with("parent directory not searchable")
    );
}

#[test]
fn chosen_file_must_exist_even_with_an_exported_cap() {
    let home = Home::new();
    let exported = Values {
        max: Some("8".into()),
        ..Values::default()
    };
    let chosen = home.0.path().join("absent.toml");
    let error = resolve(home.0.path(), &chosen, true, home.0.path(), exported).unwrap_err();
    assert_eq!(error.exit_code(), 78);
    assert!(
        error
            .to_string()
            .ends_with("absent.toml: not a regular file")
    );
}
