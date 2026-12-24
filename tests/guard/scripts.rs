use super::{Home, fs};
use std::path::Path;

pub(super) fn compare(home: &Home) {
    let scripts = home.root.join("scripts");
    fs::create_dir(&scripts).unwrap();
    large_commands(home, &scripts);
    fixtures(home, &scripts);
    commands(home, &scripts);
}
fn fixtures(home: &Home, scripts: &Path) {
    fs::write(home.root.join("kills.sh"), "pkill -f vite\n").unwrap();
    fs::write(scripts.join("kills.sh"), "pkill -f vite\n").unwrap();
    fs::write(
        scripts.join("fan.sh"),
        format!("bash {}/fan.sh\n", scripts.display()).repeat(120),
    )
    .unwrap();
    fs::write(
        scripts.join("big.sh"),
        "if [ -n \"$X\" ]; then echo \"checking $X\" >&5; fi\n".repeat(6000),
    )
    .unwrap();
    fs::write(scripts.join("many.sh"), "cat <<EOF\n".repeat(6000)).unwrap();
    for file in ["a40.sh", "b40.sh"] {
        fs::write(scripts.join(file), "echo ok\n".repeat(5000)).unwrap();
    }
}

fn commands(home: &Home, scripts: &Path) {
    let bulk: Vec<_> = (0..40)
        .map(|n| {
            let file = scripts.join(format!("bulk{n}.sh"));
            fs::write(&file, "echo ok\n".repeat(7500)).unwrap();
            format!("bash {}", file.display())
        })
        .collect();
    run(home, scripts, &bulk);
}
fn run(home: &Home, scripts: &Path, bulk: &[String]) {
    let harmless = format!("echo -e '{}'", r"echo \x41\x42 ".repeat(4000));
    for command in [
        "bash many.sh",
        &format!("cat {}| bash", "big.sh ".repeat(100)),
    ] {
        home.compare(
            &serde_json::json!({"cwd":scripts,"tool_input":{"command":command}}).to_string(),
            super::Mode::UnreadableScript,
        );
    }
    home.check(scripts, "bash big.sh");
    for command in [
        "bash fan.sh",
        "cat a40.sh b40.sh | sh",
        "echo 'echo done' >> big.sh; bash big.sh",
        "echo 'alias ll=ls' >> big.sh && source big.sh",
        &bulk.join("; "),
        &format!("{}; bash kills.sh", bulk[..5].join("; ")),
        &format!(
            "{}printf 'pkill -f vite\\n' | sh",
            format!("{harmless} | sh; ").repeat(3)
        ),
        &format!("{harmless} >> run.log; ").repeat(3),
        &format!("{harmless} | wc -c; ").repeat(3),
        "bash $TMPDIR/scripts/kills.sh",
        "bash $HOME/kills.sh",
        "bash ${HOME}/kills.sh",
        "bash ~/kills.sh",
    ] {
        home.check(scripts, command);
    }
}

fn large_commands(home: &Home, scripts: &Path) {
    let zeros = "0".repeat(65536);
    for command in [
        format!("printf '%{zeros}!'"),
        format!("printf '%{zeros}!' > out.txt; pkill -f vite"),
        format!("printf '%{zeros}!' | wc -c"),
        format!("echo '%{zeros}!' > out.txt"),
        format!("{}git push origin main", " ".repeat(128_000)),
        format!("command -{}$; git push origin main", "v".repeat(128_000)),
        format!("command -{}$; git push origin main", "vp".repeat(64000)),
        format!("timeout 5 echo{}", " agy".repeat(32000)),
        format!("pgrep -f vite | xargs {}ki", "-pp ".repeat(40)),
    ] {
        home.check(scripts, &command);
    }
}
