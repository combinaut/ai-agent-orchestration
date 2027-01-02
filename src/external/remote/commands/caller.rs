pub(super) fn session() -> Option<String> {
    let claude = std::env::var("CLAUDE_CODE_SESSION_ID").ok();
    let codex = std::env::var("CODEX_THREAD_ID").ok();
    if claude.is_some() && codex.is_some() && !inside_claude() {
        return codex;
    }
    claude.or(codex)
}

fn inside_claude() -> bool {
    let Some(target) = std::env::var("CLAUDE_PID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|p| *p > 1)
    else {
        return false;
    };
    let mut pid = rustix::process::Pid::as_raw(rustix::process::getppid()).unsigned_abs();
    for _ in 0..8 {
        if pid == target {
            return true;
        }
        let Some(parent) = shell_parent(pid) else {
            return false;
        };
        pid = parent;
    }
    false
}

#[cfg(target_os = "macos")]
fn shell_parent(pid: u32) -> Option<u32> {
    use proc_pidinfo::{Pid, ProcBSDInfo, proc_pidinfo};
    let info = proc_pidinfo::<ProcBSDInfo>(Pid(pid)).ok()??;
    let name = info.pbi_comm.map(|c| c.to_ne_bytes()[0]);
    macos_parent(&name, info.pbi_ppid.0)
}

#[cfg(target_os = "macos")]
fn macos_parent(name: &[u8], parent: u32) -> Option<u32> {
    (!name.starts_with(b"codex\0")).then_some(parent)
}

#[cfg(target_os = "linux")]
fn shell_parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (head, fields) = stat.rsplit_once(") ")?;
    if head.ends_with("(codex") {
        return None;
    }
    fields.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn macos_walk_stops_at_codex() {
    assert_eq!(macos_parent(b"codex\0", 42), None);
    assert_eq!(macos_parent(b"codex-helper\0", 42), Some(42));
}
