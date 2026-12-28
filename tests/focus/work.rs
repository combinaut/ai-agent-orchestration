use super::{BUSY, IDLE, Scan, WAIT, fs, json, lead, write};

#[test]
fn directories() {
    let mut s = Scan::new();
    let git = which::which("git").unwrap();
    std::os::unix::fs::symlink(git, s.path("git")).unwrap();
    let cwd = s.path("workspace-dir");
    s.rows(
        &json!([{"workspace_id":"w","tokens":{"owner":"a"}}]),
        &json!([lead("a","Agent::Tooling"),{"workspace_id":"w","cwd":cwd}]),
    );
    s.check(IDLE);
    fs::create_dir(&cwd).unwrap();
    s.check(BUSY);
    write(
        cwd.join(".git"),
        format!("gitdir: {}/removed/.git/worktrees/lost\n", cwd.display()),
    );
    s.check(IDLE);
}

fn workers(s: &Scan, state: &str, beta: &str) {
    let mut a = lead("a", "Alpha");
    let mut b = lead("b", "Beta");
    a["cwd"] = json!(s.path("repo"));
    b["cwd"] = json!(s.path(beta));
    s.rows(
        &json!([{"workspace_id":"w","label":"Billing-fix","tokens":{"owner":"a"}}]),
        &json!([a,b,{"workspace_id":"w","agent":"codex","agent_status":state}]),
    );
}
#[test]
fn active() {
    let mut s = Scan::new();
    workers(&s, "done", "repo");
    s.check("workers=0 focus_workers_live=0 slots=0 idle_no_worker=Alpha");
    workers(&s, "working", "repo");
    s.check("workers=1 focus_workers_live=0 slots=0 idle_no_worker=none");
}
#[test]
fn patterns() {
    let mut s = Scan::new();
    workers(&s, "working", "repo");
    let repo = s.path("repo");
    fs::create_dir_all(repo.join(".git")).unwrap();
    let cfg = repo.join(".orchestration.toml");
    let status = s.status("Beta");
    write(&status, WAIT);
    s.check("no_focus_worker=none");
    write(&cfg, "[focus]\npattern=''\n");
    s.check("no_focus_worker=none");
    write(&cfg, "[focus]\npattern='billing|invoice'\n");
    s.check("focus_workers_live=1 slots=0 idle_no_worker=Beta no_focus_worker=Beta");
    write(&cfg, "[focus]\npattern='billing'\narchitect='Beta'\n");
    s.check("no_focus_worker=none");
    write(&cfg, "[focus]\npattern='billing'\n");
    write(&status, format!("{WAIT}Paused: holiday\n"));
    s.check("idle_no_worker=none no_focus_worker=none");
    fs::remove_file(&status).unwrap();
    s.check("idle_no_worker=none no_focus_worker=none");
    write(&status, WAIT);
    write(&cfg, "[focus]\npattern='('\n");
    s.check("FOCUS READFAIL ORCH_FOCUS_PATTERN");
    write(&cfg, "[focus]\npattern='invoice'\n");
    s.cmd.env("ORCH_FOCUS_PATTERN", "billing");
    s.check("focus_workers_live=1");
    s.cmd.env_remove("ORCH_FOCUS_PATTERN");
    workers(&s, "working", "elsewhere");
    write(
        repo.join(".orchestration.local.toml"),
        "[focus]\npattern='billing'\n",
    );
    s.check("focus_workers_live=1 slots=0 idle_no_worker=Beta no_focus_worker=none");
}
