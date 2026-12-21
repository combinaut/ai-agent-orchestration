use super::*;
const FILE: &str = ".cache/review-prs/dispatched.json";
fn change(f: &Case, verb: &str, sha: &str) -> Command {
    let mut cmd = f.cmd();
    cmd.args([&format!("{verb}-dispatched"), "--url", URL, "--sha", sha]);
    cmd
}
#[test]
fn overlapping_marks() {
    let f = Case::new();
    let mut jobs = (0..8)
        .map(|i| {
            change(&f, "mark", &i.to_string())
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect::<Vec<_>>();
    for job in &mut jobs {
        assert!(job.wait().unwrap().success());
    }
    assert_eq!(f.ledger()[URL]["heads"].as_object().unwrap().len(), 8);
    for head in ["a", "b", "c"] {
        run(&mut change(&f, "claim", head), true);
    }
    run(&mut change(&f, "mark", "b"), true);
    run(&mut change(&f, "release", "a"), true);
    let data = f.ledger();
    let heads = &data[URL]["heads"];
    assert!(heads["a"].is_null());
    assert_eq!(heads["b"]["state"], "done");
    assert_eq!(heads["c"]["state"], "pending");
}
#[test]
fn retake_restoration() {
    for attempts in [0, 2] {
        let f = Case::new();
        run(change(&f, "mark", HEAD).args(["--agent", "original"]), true);
        let saved = f.ledger();
        run(change(&f, "claim", HEAD).arg("--retake"), true);
        for _ in 0..attempts {
            run(change(&f, "mark", HEAD).args(["--state", "retry"]), true);
            assert_eq!(
                f.ledger()[URL]["heads"][HEAD]["previous"],
                saved[URL]["heads"][HEAD]
            );
            run(&mut change(&f, "claim", HEAD), true);
            assert_eq!(
                f.ledger()[URL]["heads"][HEAD]["previous"],
                saved[URL]["heads"][HEAD]
            );
        }
        run(change(&f, "mark", HEAD).args(["--state", "blocked"]), true);
        run(&mut change(&f, "release", HEAD), true);
        assert_eq!(saved, f.ledger());
    }
}
#[test]
fn malformed() {
    let f = Case::new();
    for raw in ["", "{bad", "[]"] {
        f.put(FILE, raw);
        let out = run(f.cmd().args(["dispatch-queue", "--all"]), true);
        assert_eq!(
            serde_json::from_str::<Value>(&out).unwrap()["queue"],
            json!([])
        );
        run(&mut change(&f, "mark", HEAD), false);
        assert_eq!(f.read(FILE), raw);
    }
    fs::rename(f.path(FILE), f.path("old")).unwrap();
    fs::create_dir(f.path(FILE)).unwrap();
    run(f.cmd().args(["list", "--all"]), true);
    run(&mut change(&f, "mark", HEAD), false);
}
#[test]
fn moved_snapshot() {
    let f = Case::new();
    f.put(
        "search",
        &json!([{"url":URL,"headRefOid":HEAD,"myReviews":{"nodes":[{"commit":{"oid":"old"}}]}}])
            .to_string(),
    );
    let out = run(f.cmd().args(["dispatch-queue", "--all"]), true);
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap()["queue"][0]["kind"],
        "re-review"
    );
    run(f.cmd().args(["list", "--all"]), true);
    let path = f
        .path(".cache/review-prs")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let old = fs::File::open(&path).unwrap();
    f.put("search", "[]");
    run(f.cmd().args(["list", "--all"]), true);
    assert_eq!(
        serde_json::from_reader::<_, Value>(old).unwrap()[URL]["sha"],
        HEAD
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "{}");
}
