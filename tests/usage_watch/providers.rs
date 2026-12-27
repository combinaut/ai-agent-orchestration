use super::*;

#[test]
fn busy_collectors_skip_probes() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = home.join(CACHE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lock = fs::File::create(path.with_extension("lock")).unwrap();
    lock.lock().unwrap();
    tool(home, "codex", "echo hit >> \"$HOME/hits\"");
    tool(home, "agy", GEMINI);
    assert!(command(home).status().unwrap().success());
    assert!(!home.join("hits").exists());
    assert!(!path.exists());
    drop(lock);
    assert!(command(home).status().unwrap().success());
    assert!(home.join("hits").exists());
}

#[test]
fn disabled_probes_leave_saved_readings_available_on_reenable() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    tool(home, "codex", "echo codex >> \"$HOME/hits\"");
    tool(home, "agy", GEMINI);
    let hits = home.join("hits");
    assert!(
        command(home)
            .env("ORCH_PROVIDERS", "claude")
            .status()
            .unwrap()
            .success()
    );
    assert!(!hits.exists());
    tool(home, "codex", CODEX);
    let saved = collect(home);
    assert_eq!(saved["limits"]["codex"][0]["used"], 13.);
    assert_eq!(fs::read_to_string(hits).unwrap(), "hit\n");
    assert!(
        command(home)
            .env("ORCH_PROVIDERS", "claude")
            .status()
            .unwrap()
            .success()
    );
    let cache: Value = serde_json::from_slice(&fs::read(home.join(CACHE)).unwrap()).unwrap();
    assert_eq!(cache["limits"]["codex"][0]["used"], 13.);
    assert_eq!(cache["limits"]["gemini"][0]["used"], 50.);
}
