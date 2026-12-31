use super::*;

const CANCEL: &str = "printf '───\\n❯ draft\\n───\\n'";

#[test]
fn cancelled_question_stays_hidden_across_rotating_rounds() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let agents = asking(&paths, 9);
    let mut cache = Readings::default();
    let script = format!("if [ \"$3\" = p2 ]; then {CANCEL}; fi");
    for _ in 0..9 {
        let names = visible(&paths, &agents, &mut cache, &script, TEST_BUDGET);
        assert_eq!(names.len(), 8);
        assert!(!names.iter().any(|(owner, _)| owner == "p2"));
    }
}

#[test]
fn slow_and_failed_probes_keep_the_last_confirmed_cancellation() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let agents = asking(&paths, 4);
    let mut cache = Readings::default();
    let script = format!("if [ \"$3\" = p3 ]; then {CANCEL}; fi");
    let slow = Duration::from_millis(200);
    for (command, budget, expected) in [
        (script.as_str(), TEST_BUDGET, 3),
        ("exec /bin/sleep 0.06", slow, 3),
        ("exit 1", TEST_BUDGET, 3),
        ("exit 0", TEST_BUDGET, 4),
        ("exit 1", TEST_BUDGET, 4),
    ] {
        let names = visible(&paths, &agents, &mut cache, command, budget);
        assert_eq!(names.len(), expected, "{command}");
    }
}

#[test]
fn replacement_question_in_the_same_pane_is_visible_immediately() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let agents = asking(&paths, 1);
    let mut cache = Readings::default();
    assert_eq!(
        visible(&paths, &agents, &mut cache, CANCEL, TEST_BUDGET),
        []
    );
    let file = paths.orch.state("questions").join("p0.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    record["tool"] = "next".into();
    fs::write(&file, record.to_string()).unwrap();
    fs::File::open(file)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    assert_eq!(
        visible(&paths, &agents, &mut cache, CANCEL, TEST_BUDGET),
        [("p0".into(), "Proceed?".into())]
    );
}

#[test]
fn shrinking_roster_keeps_the_remaining_pane() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let agents = asking(&paths, 3);
    let mut cache = Readings::default();
    assert_eq!(
        visible(&paths, &agents, &mut cache, "exit 0", TEST_BUDGET).len(),
        3
    );
    assert_eq!(
        visible(&paths, &agents[..1], &mut cache, "exit 0", TEST_BUDGET),
        [("p0".into(), "Proceed?".into())]
    );
}

#[test]
fn busy_panes_skip_composer_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let mut agents = asking(&paths, 1);
    let log = tmp.path().join("calls");
    let script = format!("touch '{}'", log.display());
    let mut cache = Readings::default();
    for status in ["working", "blocked"] {
        agents[0]["agent_status"] = status.into();
        assert_eq!(
            visible(&paths, &agents, &mut cache, &script, TEST_BUDGET).len(),
            1
        );
    }
    assert!(!log.exists());
}

#[test]
fn a_missing_pane_or_record_forgets_its_cancellation() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let agents = asking(&paths, 1);
    let mut cache = Readings::default();
    let file = paths.orch.state("questions").join("p0.json");
    let saved = file.with_extension("saved");
    for remove_record in [false, true] {
        assert_eq!(
            visible(&paths, &agents, &mut cache, CANCEL, TEST_BUDGET),
            []
        );
        if remove_record {
            fs::rename(&file, &saved).unwrap();
            assert_eq!(
                visible(&paths, &agents, &mut cache, "exit 1", TEST_BUDGET),
                []
            );
            fs::rename(&saved, &file).unwrap();
        } else {
            assert_eq!(visible(&paths, &[], &mut cache, "exit 1", TEST_BUDGET), []);
        }
        assert_eq!(
            visible(&paths, &agents, &mut cache, "exit 1", TEST_BUDGET),
            [("p0".into(), "Proceed?".into())]
        );
    }
}

#[test]
fn rotated_probes_keep_each_question_with_its_pane() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let mut agents = asking(&paths, 2);
    agents[1]["agent_status"] = "blocked".into();
    let file = paths.orch.state("questions").join("p1.json");
    let body = fs::read_to_string(&file)
        .unwrap()
        .replace("Proceed?", "Ship?");
    fs::remove_file(&file).unwrap();
    fs::write(file, body).unwrap();
    let mut cache = Readings::default();
    for _ in 0..2 {
        assert_eq!(
            visible(&paths, &agents, &mut cache, "exit 0", TEST_BUDGET),
            [
                ("p0".into(), "Proceed?".into()),
                ("p1".into(), "Ship?".into())
            ]
        );
    }
}
