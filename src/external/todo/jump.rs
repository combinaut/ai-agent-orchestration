use serde_json::Value;
use std::time::{Duration, Instant};
use subprocess::{Exec, Redirection};

fn run(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let mut child = Exec::cmd(program)
        .args(args.iter().copied())
        .stdin(Redirection::None)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .start()
        .ok()?;
    let result = read(&mut child);
    if result.is_none() {
        let _ = child.kill();
    }
    result
}

fn read(child: &mut subprocess::Job) -> Option<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let (output, _) = child
        .communicate()
        .ok()?
        .limit_time(Duration::from_secs(5))
        .limit_size(4 * 1024 * 1024)
        .read()
        .ok()?;
    let status = child
        .wait_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()??;
    status.success().then_some(output)
}

pub(super) fn report(herdr: &str, pane: &str, count: usize) {
    let tab = if count == 0 {
        ["--clear-token", "tabbar"]
    } else {
        ["--token", &format!("tabbar=To-do {count}")]
    };
    run(
        herdr,
        &[
            "pane",
            "report-metadata",
            pane,
            "--source",
            "orchestrate",
            "--token",
            &format!("todo={count}"),
            tab[0],
            tab[1],
        ],
    );
}

fn agent<'a>(rows: &'a Value, target: &str) -> Option<&'a str> {
    let rows = rows["result"]["agents"].as_array()?;
    let direct = rows.iter().find(|r| {
        r["name"] == target
            && !matches!(
                r["tokens"]["role"].as_str(),
                Some("architect" | "coordinator")
            )
    });
    direct.or_else(|| {
        rows.iter()
            .filter(|r| {
                r["name"] == target
                    || r["terminal_title_stripped"] == target
                    || r["tokens"]["session"] == target
                    || (target == "Coordinator" && r["tokens"]["role"] == "coordinator")
            })
            .max_by_key(|r| r["revision"].as_u64().unwrap_or(0))
    })?["name"]
        .as_str()
}

pub(super) fn jump(herdr: &str, text: &str) -> Result<String, String> {
    let Some(target) = text
        .rsplit_once(" -> ")
        .map(|(_, t)| t.trim())
        .filter(|s| !s.is_empty())
    else {
        return Err("no target".into());
    };
    if target.starts_with("https://") || target.starts_with("http://") {
        let opened = if cfg!(target_os = "macos") {
            run("open", &["-a", "Google Chrome", target])
        } else {
            run("xdg-open", &[target])
        };
        return opened
            .map(|_| format!("opened {target}"))
            .ok_or_else(|| format!("open failed: {target}"));
    }
    let bytes = run(herdr, &["agent", "list"]).ok_or("agent list failed")?;
    let list = serde_json::from_slice(&bytes).unwrap_or_default();
    let name = agent(&list, target).ok_or_else(|| format!("not found: {target}"))?;
    run(herdr, &["agent", "focus", name])
        .map(|_| format!("focused {name}"))
        .ok_or_else(|| format!("focus failed: {name}"))
}
