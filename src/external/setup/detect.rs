use super::{Facts, Path, PathBuf, child, env, variable};
use crate::domain::setup::tools::{Detection, TOOLS};

fn output(bin: &Path, args: &[&str]) -> String {
    child::run(bin, |c| c.args(args))
        .ok()
        .filter(|o| o.status.success())
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

fn checks(facts: &Facts, version: &str) -> Vec<String> {
    let font = if facts.integration.font.is_some() {
        "○ Sidebar icon font  will install"
    } else if facts.settings.herdr {
        "✓ Sidebar icon font"
    } else {
        "○ Sidebar icon font  skipped"
    };
    vec![
        format!("✓ {} · {}", env::consts::OS, env::consts::ARCH),
        format!("✓ {}", output(Path::new("git"), &["--version"])),
        if version.is_empty() {
            "○ Herdr  not found".into()
        } else {
            format!("✓ {version}")
        },
        font.into(),
    ]
}
pub(crate) fn detect(facts: &Facts) -> Detection {
    let home = &facts.layout.home;
    let herdr = which::which("herdr").unwrap_or_else(|_| home.join(".local/bin/herdr"));
    let socket = variable("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("herdr/herdr.sock");
    let version = output(&herdr, &["--version"]);
    let checks = checks(facts, &version);
    let author = if facts.settings.families.author {
        String::new()
    } else {
        output(Path::new("gh"), &["api", "user", "-q", ".login"])
    };
    Detection {
        found: TOOLS.each_ref().map(|tool| {
            which::which(tool.command).is_ok()
                || tool.id == "cursor" && which::which("agent").is_ok()
        }),
        checks,
        author,
        bin: herdr.display().to_string(),
        socket: socket.display().to_string(),
    }
}
