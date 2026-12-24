use super::*;

#[test]
fn systemd_failures_are_setup_errors() {
    for (unit, step) in [
        ("watcher.service", "restart"),
        ("orch.coord-legacy-map.service", "daemon-reload"),
    ] {
        let mut calls = vec![];
        let result = systemd(Path::new(unit), unit, Mode::Register, |args| {
            calls.push(args[1].to_owned());
            (args[1] != step)
                .then_some(())
                .ok_or_else(|| Error::Probe("exit status: 3".into()))
        });
        assert!(result.is_err());
        assert_eq!(calls.last().unwrap(), step);
    }
}

fn watcher(f: &Facts, name: &str) -> String {
    let (system, ext) = match f.layout.system {
        System::Linux => ("linux", "service"),
        System::Mac => ("macos", "plist"),
    };
    let file =
        format!("coordinator/watchers/service/{system}/orch.coord-watcher-{name}.{ext}.template");
    let raw = read(Path::new(&file)).unwrap();
    let rendered = template(f, &machine::paths(&raw).unwrap()).unwrap();
    assert!(!rendered.contains("@ORCH_"));
    assert!(rendered.contains("ORCH_CONFIG"));
    assert!(rendered.contains(&substitute(f, "CONFIG").unwrap()));
    assert!(rendered.contains("/a b/.orch"));
    rendered
}

fn check_cadence(f: &Facts) {
    let inbox = watcher(f, "inbox-context");
    assert!(inbox.contains("inbox-context"));
    for (mode, seconds) in [
        ("host", 60),
        ("hog", 5),
        ("balance", 60),
        ("workers", 60),
        ("audit", 1800),
        ("update", 900),
    ] {
        let rendered = watcher(f, mode);
        assert!(rendered.contains("/bin/orch") && rendered.contains(mode));
        assert!(rendered.contains("/.orch/state/watchers"));
        let needle = match f.layout.system {
            System::Mac => format!("<string>{seconds}</string>"),
            System::Linux => format!("\"--interval\" \"{seconds}\""),
        };
        assert!(rendered.contains(&needle), "{rendered}");
    }
}

fn service_facts() -> Facts {
    let mut f = Facts::default();
    f.layout.home = "/a b".into();
    f.layout.orch = "/a b/.orch".into();
    for (key, value) in [
        ("PATH", "/bin"),
        ("EXECUTABLE", "/bin/orch"),
        ("HERDR_BIN", "/bin/herdr"),
        ("HERDR_SOCKET", "/tmp/socket"),
    ] {
        f.settings
            .placeholders
            .insert(format!("ORCH_{key}"), value.into());
    }
    f
}

#[test]
fn shared_inbox_intervals_and_config() {
    let mut f = service_facts();
    for system in [System::Mac, System::Linux] {
        f.layout.system = system;
        f.settings.path = "/a b/.orch/settings.toml".into();
        check_cadence(&f);
        f.settings.path = "/a b/custom & <audit>.toml".into();
        check_cadence(&f);
        let usage = watcher(&f, "usage");
        assert!(usage.contains("/bin/orch") && usage.contains("usage"));
        assert!(!usage.contains("--interval"));
        for_remaining(&f);
    }
}

fn for_remaining(f: &Facts) {
    for mode in ["answers", "pulls", "context", "todo"] {
        watcher(f, mode);
    }
}

#[test]
fn rendered_linux_units_pass_systemd_verify() {
    let mut f = service_facts();
    f.layout.system = System::Linux;
    f.settings.path = "/a b/custom config.toml".into();
    f.units.legacy_repo = Some("/a b/project".into());
    f.settings
        .placeholders
        .insert("ORCH_EXECUTABLE".into(), "/bin/true".into());
    let dir = tempfile::tempdir().unwrap();
    let mut verify = std::process::Command::new("systemd-analyze");
    verify.arg("verify");
    let sources = [
        "coordinator/watchers/service/linux",
        "coordinator/service/linux",
    ];
    let entries = sources
        .iter()
        .flat_map(|source| std::fs::read_dir(source).unwrap());
    for entry in entries {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "template") {
            continue;
        }
        let raw = read(&path).unwrap();
        let rendered = template(&f, &machine::paths(&raw).unwrap()).unwrap();
        let unit = dir.path().join(path.file_stem().unwrap());
        std::fs::write(&unit, rendered).unwrap();
        verify.arg(unit);
    }
    verify_units(verify);
}

fn verify_units(mut verify: std::process::Command) {
    if !cfg!(target_os = "linux") {
        return;
    }
    match verify.status() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("systemd-analyze unavailable");
        }
        result => assert!(result.unwrap().success()),
    }
}
