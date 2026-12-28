use super::{Path, Result, fs, ok, worker};
use std::process::Stdio;

pub(super) fn checks() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let usage = home.join(".claude/context-usage");
    fs::create_dir_all(&usage)?;
    fs::write(
        usage.join("session.usage"),
        r#"{"model":"sonnet","cost_usd":1.5}"#,
    )?;
    let mut cmd = worker(home)?;
    cmd.args(["pane", "close", "p"]);
    ok(cmd.output()?)?;
    ok(cmd.output()?)?;
    let text = fs::read_to_string(home.join(".claude/coordinator/usage-ledger.tsv"))?;
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("closed_at\towner\tworkspace_label\tagent_name\tpane\tsession_id\tmodel\tcost_usd")
    );
    assert_eq!(lines.clone().count(), 2);
    let stamp = regex::Regex::new(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d$")?;
    for line in lines {
        let (at, rest) = line.split_once('\t').ok_or("timestamp")?;
        assert!(stamp.is_match(at));
        assert_eq!(rest, "a\tlabel two\tjob\tp\tsession\tsonnet\t1.5");
    }
    for fault in ["FAIL", "EMPTY", "LOOKUP", "PARTIAL", "APPEND"] {
        failure(fault, false)?;
    }
    failure("LOOKUP", true)?;
    failure("APPEND", true)?;
    recovery(home)
}
fn failure(fault: &str, unwritable: bool) -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let root = home.join(".claude/coordinator");
    let ledger = root.join("usage-ledger.tsv");
    if fault == "APPEND" {
        fs::create_dir_all(&ledger)?;
    }
    let mut cmd = worker(home)?;
    cmd.env(fault, "1").args(["pane", "close", "p"]);
    if unwritable {
        let file = home.join("stderr");
        fs::write(&file, "")?;
        cmd.stderr(Stdio::from(fs::File::open(file)?));
    }
    let out = cmd.output()?;
    let closed = fault != "FAIL";
    assert_eq!(out.status.code(), Some(i32::from(!closed)));
    assert_eq!(home.join("closed").exists(), closed);
    assert_eq!(root.join("watchers/prod-context/closed/p").exists(), closed);
    assert_eq!(ledger.exists(), fault == "APPEND");
    warnings(fault, unwritable, out)
}
fn warnings(fault: &str, unwritable: bool, out: std::process::Output) -> Result {
    if fault == "EMPTY" {
        assert_eq!(out.stderr, b"");
        assert_eq!(out.stdout, b"");
    } else if fault != "FAIL" && !unwritable {
        assert!(String::from_utf8(out.stderr)?.contains("warning: usage ledger line not written"));
    }
    Ok(())
}

fn recovery(home: &Path) -> Result {
    let store = home.join(".gemini/antigravity-cli/conversations");
    fs::create_dir_all(&store)?;
    let id = "11111111-1111-1111-1111-111111111111";
    let db = rusqlite::Connection::open(store.join(format!("{id}.db")))?;
    db.execute_batch("CREATE TABLE trajectory_metadata_blob(data BLOB)")?;
    let mut blob = vec![];
    prost::encoding::string::encode(1, &format!("file://{}", home.display()), &mut blob);
    db.execute("INSERT INTO trajectory_metadata_blob VALUES (?)", [blob])?;
    let mut cmd = worker(home)?;
    cmd.env("HERDR_PANE_ID", "q")
        .env("HERDR_WORKSPACE_ID", "a")
        .args(["worker", "close", "p", "--task", "job"]);
    for (kind, resume) in [
        ("codex", "codex resume session"),
        ("claude", "claude --resume session"),
        (
            "agy",
            "agy --conversation 11111111-1111-1111-1111-111111111111",
        ),
    ] {
        let line = ok(cmd.env("KIND", kind).output()?)?;
        assert!(line.trim_end().ends_with(resume), "{line}");
        assert!(
            fs::read_to_string(home.join(".claude/coordinator/status/workspace-a.md"))?
                .contains(&line)
        );
    }
    Ok(())
}
