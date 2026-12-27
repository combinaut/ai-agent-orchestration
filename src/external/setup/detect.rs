use super::uninstall::tool;
use super::{Facts, Path, PathBuf, child, env, variable};
use crate::domain::setup::tools::{Detection, TOOLS};

fn output(bin: &Path, args: &[&str]) -> String {
    child::run(bin, |c| c.args(args))
        .ok()
        .filter(|o| o.status.success())
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

fn herdr_check(state: &super::Herdr, version: &str) -> String {
    if !version.is_empty() {
        format!("✔ {version}")
    } else if *state == super::Herdr::Install {
        "○ Herdr  not found · setup will install it for you".into()
    } else {
        "○ Herdr  not found".into()
    }
}

#[test]
fn missing_herdr_announces_installation() {
    assert_eq!(
        herdr_check(&super::Herdr::Install, ""),
        "○ Herdr  not found · setup will install it for you"
    );
}

fn checks(facts: &Facts, version: &str) -> Vec<String> {
    let font = if facts.integration.font.is_some() {
        "○ Sidebar icon font  will install"
    } else if facts.settings.herdr {
        "✔ Sidebar icon font"
    } else {
        "○ Sidebar icon font  skipped"
    };
    vec![
        format!("✔ {} · {}", env::consts::OS, env::consts::ARCH),
        format!("✔ {}", output(Path::new("git"), &["--version"])),
        herdr_check(&facts.integration.herdr, version),
        font.into(),
    ]
}
pub(crate) fn detect(facts: &Facts) -> Detection {
    let home = &facts.layout.home;
    let herdr = absolute(super::herdr_binary(home));
    let socket = herdr_socket(home);
    let version = output(&herdr, &["--version"]);
    let checks = checks(facts, &version);
    let author = if facts.settings.families.author {
        String::new()
    } else {
        tool(&facts.layout.orch, "gh")
            .map_or_default(|bin| output(&bin, &["api", "user", "--jq", ".login"]))
    };
    Detection {
        home: home.clone(),
        codex_model: codex_model(&facts.layout.codex).unwrap_or_default(),
        found: std::array::from_fn(|i| {
            TOOLS[i].detected(|name| tool(&facts.layout.orch, name).is_some())
        }),
        checks,
        author,
        bin: herdr.display().to_string(),
        socket: socket.display().to_string(),
    }
}

pub(super) fn herdr_socket(home: &Path) -> PathBuf {
    variable("HERDR_SOCKET_PATH").map_or_else(
        || {
            variable("XDG_CONFIG_HOME")
                .map_or_else(|| home.join(".config"), PathBuf::from)
                .join("herdr/herdr.sock")
        },
        PathBuf::from,
    )
}

fn absolute(bin: PathBuf) -> PathBuf {
    if bin.is_absolute() {
        return bin;
    }
    env::current_dir().map_or_else(|_| bin.clone(), |cwd| cwd.join(&bin))
}

fn codex_model(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("config.toml")).ok()?;
    let doc = text.parse::<toml::Table>().ok()?;
    Some(doc.get("model")?.as_str()?.to_owned())
}

#[test]
fn discovered_paths_and_model() {
    let home = tempfile::tempdir().unwrap();
    let bin = absolute("rel-bin/herdr".into());
    assert!(bin.is_absolute() && bin.ends_with("rel-bin/herdr"));
    std::fs::write(home.path().join("config.toml"), "model='fixture'").unwrap();
    assert_eq!(codex_model(home.path()).as_deref(), Some("fixture"));
}
