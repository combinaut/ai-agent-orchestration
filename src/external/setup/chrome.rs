use super::{Facts, Path, System, child, fs, variable};
use std::time::Duration;
use subprocess::{Exec, Redirection};

fn installed(profile: &Path) -> bool {
    let Ok(dirs) = fs::read_dir(profile) else {
        return false;
    };
    dirs.flatten()
        .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
        .any(|d| {
            ["Preferences", "Secure Preferences"]
                .iter()
                .any(|name| has_extension(&d.path().join(name)))
        })
}

fn has_extension(file: &Path) -> bool {
    let id = include_str!("../../../chrome/pr-tabs/extension.id").trim();
    if !file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
    {
        return false;
    }
    fs::read(file)
        .ok()
        .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
        .is_some_and(|json| json["extensions"]["settings"].get(id).is_some())
}

fn graphical(system: &System, has: impl Fn(&str) -> bool) -> bool {
    !has("SSH_CONNECTION")
        && !has("SSH_TTY")
        && (*system == System::Mac || has("DISPLAY") || has("WAYLAND_DISPLAY"))
}

fn execute(probes: &child::Probes, program: &str, args: &[&str], input: Option<&str>) -> bool {
    if probes.closed() {
        return false;
    }
    if args == ["chrome://extensions"] {
        use std::process::{Command, Stdio};
        return Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
    }
    let command = Exec::cmd(program).args(args);
    let result = if let Some(text) = input {
        probes.run(command.stdin(text.to_owned()), Duration::from_secs(5))
    } else {
        probes.run(command.stdin(Redirection::Null), child::LIMIT)
    };
    result.is_ok_and(|output| output.status.success())
}

pub(crate) fn guide(facts: &Facts) -> Option<String> {
    guide_with_probes(facts, &child::Probes::default())
}

pub(crate) fn guide_with_probes(facts: &Facts, probes: &child::Probes) -> Option<String> {
    let gui = graphical(&facts.layout.system, |name| variable(name).is_some());
    steps(facts, gui, |program, args, input| {
        execute(probes, program, args, input)
    })
}

fn steps(
    facts: &Facts,
    gui: bool,
    mut run: impl FnMut(&str, &[&str], Option<&str>) -> bool,
) -> Option<String> {
    let profile = facts.integration.chrome.as_ref()?;
    if !gui || facts.links_only || installed(profile) {
        return None;
    }
    let path = facts
        .layout
        .repo
        .join("chrome/pr-tabs/extension")
        .canonicalize()
        .ok()?;
    let folder = path.to_str()?;
    let url = "chrome://extensions";
    let (shortcut, copied) = match facts.layout.system {
        System::Mac => {
            if !run("open", &["-a", "Google Chrome", url], None) {
                return None;
            }
            ("⌘⇧G", run("pbcopy", &[], Some(folder)))
        }
        System::Linux => {
            let browser = ["google-chrome", "google-chrome-stable"]
                .into_iter()
                .find(|name| which::which(name).is_ok())?;
            if !run(browser, &["--version"], None) || !run(browser, &[url], None) {
                return None;
            }
            ("Ctrl+L", copy_linux(&mut run, folder))
        }
    };
    let what = if copied { "paste" } else { folder };
    Some(format!(
        "load once       Developer mode on → Load unpacked → {shortcut} → {what} → Open"
    ))
}

fn copy_linux(run: &mut impl FnMut(&str, &[&str], Option<&str>) -> bool, folder: &str) -> bool {
    variable("WAYLAND_DISPLAY").is_some() && run("wl-copy", &[], Some(folder))
        || variable("DISPLAY").is_some() && run("xclip", &["-selection", "clipboard"], Some(folder))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn assert_load(facts: &Facts, extension: &Path) {
        let mut calls = vec![];
        let hint = steps(facts, true, |name, args, input| {
            calls.push((name.to_string(), args.join(" "), input.map(str::to_owned)));
            true
        })
        .unwrap();
        assert_eq!(
            hint,
            "load once       Developer mode on → Load unpacked → ⌘⇧G → paste → Open"
        );
        assert_eq!(
            calls,
            vec![
                (
                    "open".into(),
                    "-a Google Chrome chrome://extensions".into(),
                    None
                ),
                (
                    "pbcopy".into(),
                    String::new(),
                    Some(extension.canonicalize().unwrap().display().to_string())
                )
            ]
        );
    }
    #[test]
    fn load_steps_require_local_browser_and_missing_extension() {
        let dir = tempfile::tempdir().unwrap();
        let mut facts = Facts::default();
        facts.layout.repo = dir.path().into();
        facts.layout.system = System::Mac;
        let extension = dir.path().join("chrome/pr-tabs/extension");
        fs::create_dir_all(&extension).unwrap();
        assert!(steps(&facts, true, |_, _, _| panic!()).is_none());
        facts.integration.chrome = Some(dir.path().into());
        assert!(!graphical(&System::Mac, |key| key == "SSH_CONNECTION"));
        assert!(!graphical(&System::Linux, |_| false));
        assert!(steps(&facts, false, |_, _, _| panic!()).is_none());
        assert!(
            steps(&facts, true, |name, _, _| {
                assert_eq!(name, "open");
                false
            })
            .is_none()
        );
        assert_load(&facts, &extension);
        fs::create_dir(dir.path().join("Profile 2")).unwrap();
        let id = include_str!("../../../chrome/pr-tabs/extension.id").trim();
        fs::write(
            dir.path().join("Profile 2/Secure Preferences"),
            serde_json::json!({"extensions":{"settings":{(id):{}}}}).to_string(),
        )
        .unwrap();
        assert!(steps(&facts, true, |_, _, _| panic!()).is_none());
    }
}
