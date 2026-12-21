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
            if args[1] == step {
                return Err(Error::Probe("exit status: 3".into()));
            }
            Ok(())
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
    assert!(inbox.contains("notify-inbox.sh"));
    for (mode, seconds) in [
        ("host", 60),
        ("hog", 5),
        ("balance", 60),
        ("workers", 60),
        ("audit", 1800),
    ] {
        let rendered = watcher(f, mode);
        let command = mode.strip_suffix('s').unwrap_or(mode);
        assert!(rendered.contains(&format!("coord-{command}-watch.sh")));
        assert!(rendered.contains("/.orch/state/watchers"));
        assert!(inbox.contains(mode));
        let needle = match f.layout.system {
            System::Mac => format!("<string>{seconds}</string>"),
            System::Linux => format!("\"--interval\" \"{seconds}\""),
        };
        assert!(rendered.contains(&needle), "{rendered}");
    }
}

#[test]
fn shared_inbox_intervals_and_config() {
    let mut f = Facts::default();
    f.layout.home = "/a b".into();
    f.layout.orch = "/a b/.orch".into();
    for (key, value) in [
        ("PATH", "/bin"),
        ("SERVICE_PYTHON", "/bin/interpreter"),
        ("HERDR_BIN", "/bin/herdr"),
        ("HERDR_SOCKET", "/tmp/socket"),
    ] {
        f.settings
            .placeholders
            .insert(format!("ORCH_{key}"), value.into());
    }
    for system in [System::Mac, System::Linux] {
        f.layout.system = system;
        f.settings.path = "/a b/.orch/settings.toml".into();
        check_cadence(&f);
        f.settings.path = "/a b/custom & <audit>.toml".into();
        check_cadence(&f);
        let usage = watcher(&f, "usage");
        assert!(usage.contains("coord-usage-watch.sh") && usage.contains("--loop"));
        assert!(!usage.contains("--interval"));
        for_remaining(&f);
    }
}

fn for_remaining(f: &Facts) {
    for mode in ["answers", "pulls", "context", "todo"] {
        watcher(f, mode);
    }
}
