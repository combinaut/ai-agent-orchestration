mod rounds;
use super::*;
use crate::external::remote::todo::{self, Readings};
use read_only::seed_aged_question;

const TEST_BUDGET: Duration = Duration::from_secs(5);

#[test]
fn parked_and_cancelled_questions_leave_the_record_intact() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    let file = seed_aged_question(&paths);
    let agent = json!({"pane_id":"p3","workspace_id":"w3","agent":"claude","agent_status":"idle"});
    let bin = home.path().join("fake-herdr");
    let ctx = questions::remote::Context::for_test(&paths, bin.display().to_string(), TEST_BUDGET);
    let dir = paths.claude.root().join("coordinator/status");
    fs::create_dir_all(&dir).unwrap();
    let status = dir.join("workspace-w3.md");
    fs::write(&status, "Paused: parked workspace=w3\n").unwrap();
    assert_eq!(
        ctx.checks(&mut questions::remote::Cancellations::new())
            .read(&paths, &agent)
            .unwrap(),
        Vec::<String>::new()
    );
    fs::write(status, "Active\n").unwrap();
    fs::write(&bin, "#!/bin/sh\nprintf '───\\n❯ draft\\n───\\n'\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        ctx.checks(&mut questions::remote::Cancellations::new())
            .read(&paths, &agent)
            .unwrap(),
        Vec::<String>::new()
    );
    assert!(file.exists());
}

#[test]
fn uncertain_composers_keep_each_question_visible() {
    for (count, script, expected, budget) in [
        (9, "exit 0", 9, TEST_BUDGET),
        (3, "if [ \"$3\" = p1 ]; then exit 1; fi", 3, TEST_BUDGET),
        (4, "exec /bin/sleep 0.06", 4, Duration::from_millis(200)),
        (
            3,
            "if [ \"$3\" = p1 ]; then printf '───\\n❯ draft\\n───\\n'; fi",
            2,
            TEST_BUDGET,
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let paths = temp_paths(tmp.path());
        let agents = asking(&paths, count);
        let names = visible(&paths, &agents, &mut Readings::default(), script, budget);
        assert_eq!(names.len(), expected);
    }
}

fn visible(
    paths: &Paths,
    agents: &[Value],
    cache: &mut Readings,
    script: &str,
    budget: Duration,
) -> Vec<(String, String)> {
    let mut agents = agents.to_vec();
    let ctx = probe(paths, script, budget);
    let live = Live::poll(paths, &mut agents, &ctx, &mut cache.pane_checks).unwrap();
    let snap = todo::poll(cache, paths, Some(live), 1);
    assert!(snap.failures.is_empty(), "{script}: {:?}", snap.failures);
    snap.questions
        .into_iter()
        .map(|q| (q.owner, q.title))
        .collect()
}

fn asking(paths: &Paths, count: usize) -> Vec<Value> {
    let file = seed_aged_question(paths);
    (0..count)
        .map(|i| {
            let pane = format!("p{i}");
            if i != 3 {
                fs::hard_link(&file, file.with_file_name(format!("{pane}.json"))).unwrap();
            }
            json!({"pane_id":pane,"name":pane,"agent":"claude","agent_status":"idle"})
        })
        .collect()
}

fn probe(paths: &Paths, script: &str, budget: Duration) -> questions::remote::Context {
    use std::os::unix::fs::PermissionsExt;
    let bin = paths.claude.home().join("fake-herdr");
    fs::write(&bin, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    questions::remote::Context::for_test(paths, bin.display().to_string(), budget)
}

#[test]
fn later_rounds_check_skipped_panes_within_the_probe_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = temp_paths(tmp.path());
    let agents = asking(&paths, 9);
    let log = tmp.path().join("calls");
    let ctx = probe(
        &paths,
        &format!("echo \"$3\" >> '{}'", log.display()),
        TEST_BUDGET,
    );
    let mut checks = PaneChecks::default();
    for _ in 0..2 {
        Live::poll(&paths, &mut agents.clone(), &ctx, &mut checks).unwrap();
    }
    let calls = fs::read_to_string(log).unwrap();
    assert_eq!(calls.lines().count(), 16);
    assert_eq!(calls.lines().nth(8), Some("p8"));
}
