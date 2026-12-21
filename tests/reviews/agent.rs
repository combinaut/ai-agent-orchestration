use super::*;
use std::io::Read;
pub(crate) fn run() {
    let home = PathBuf::from(env::var_os("CASE").unwrap());
    let args = env::args().collect::<Vec<_>>();
    assert!(Path::new(&args[0]).is_absolute());
    for key in ["PYTHONPATH", "PYTHONHOME", "NODE_OPTIONS"] {
        assert!(env::var_os(key).is_none());
    }
    let mut prompt = String::new();
    std::io::stdin().read_to_string(&mut prompt).unwrap();
    let role = prompt
        .lines()
        .next()
        .unwrap()
        .strip_prefix("ROLE: ")
        .unwrap();
    failure(&home, role);
    let id = job_id(&prompt);
    check_diff(&prompt, &home, &id);
    if role == "validator" {
        fs::write(home.join("validator-prompt"), &prompt).unwrap();
    }
    if env::var("CHANGE").as_deref() == Ok(role) {
        fs::write(env::var_os("DEST").unwrap(), "changed").unwrap();
    }
    let answer = answer(role);
    if args[1] == "exec" {
        codex(&args, &home, &prompt, &id, &answer);
    } else {
        claude(&args, &home, &prompt, &id, &answer);
    }
}
fn after<'a>(args: &'a [String], key: &str) -> &'a str {
    &args[args.iter().position(|x| x == key).unwrap() + 1]
}
fn codex(args: &[String], dir: &Path, prompt: &str, id: &str, answer: &Value) {
    assert_eq!(&args[1..4], ["exec", "-m", "gpt-test"]);
    assert_eq!(after(args, "-s"), "read-only");
    assert_eq!(after(args, "-c"), "project_doc_max_bytes=0");
    assert!(args.iter().any(|x| x == "--ignore-user-config"));
    assert!(Path::new(after(args, "--output-schema")).is_file());
    assert!(!args.iter().any(|x| x == "--ephemeral"));
    let user =
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":prompt}});
    let reply = json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":answer.to_string()}});
    let meta = json!({"type":"session_meta","payload":{"id":id}});
    let folder = dir.join("sessions/day");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("rollout-{id}.jsonl")),
        format!("{meta}\n{user}\n{reply}"),
    )
    .unwrap();
    fs::write(after(args, "-o"), answer.to_string()).unwrap();
    println!("{}", json!({"type":"thread.started","thread_id":id}));
}
fn claude(args: &[String], dir: &Path, prompt: &str, id: &str, answer: &Value) {
    assert_eq!(&args[1..4], ["-p", "--model", "sonnet"]);
    assert_eq!(after(args, "--permission-mode"), "dontAsk");
    assert_eq!(after(args, "--setting-sources"), "user");
    assert_eq!(after(args, "--tools"), "Read,Grep,Glob");
    assert!(!args.iter().any(|a| a.contains("Bash")));
    assert_eq!(
        &args[args.len() - 4..],
        ["--disallowedTools", "Edit", "Write", "NotebookEdit"]
    );
    let user = json!({"type":"user","sessionId":id,"message":{"role":"user","content":prompt}});
    let reply = json!({"type":"assistant","sessionId":id,"message":{"role":"assistant","content":[{"type":"tool_use","name":"StructuredOutput","input":answer}]}});
    let folder = dir.join("projects/repo");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("{id}.jsonl")),
        format!("{user}\n{reply}"),
    )
    .unwrap();
    println!("{}", json!({"session_id":id,"structured_output":answer}));
}
fn check_diff(prompt: &str, home: &Path, id: &str) {
    let diff = prompt
        .split_once(" is in ")
        .unwrap()
        .1
        .split_once(".diff;")
        .unwrap()
        .0
        .to_owned()
        + ".diff";
    assert!(!Path::new(&diff).starts_with(env::current_dir().unwrap()));
    let bytes = fs::read(&diff).unwrap();
    assert!(
        bytes.windows(5).any(|s| s == b"+caf\xe9") || bytes.windows(8).any(|s| s == b"+literal")
    );
    if diff.contains("slice-") && bytes.windows(8).any(|s| s == b"+literal") {
        assert!(!String::from_utf8_lossy(&bytes).contains("latin.txt"));
    }
    fs::write(home.join(id), diff).unwrap();
}
fn job_id(prompt: &str) -> String {
    let binding: Value = serde_json::from_str(
        prompt
            .lines()
            .nth(2)
            .unwrap()
            .strip_prefix("Sweep binding: ")
            .unwrap(),
    )
    .unwrap();
    binding["sweep_index"]
        .as_u64()
        .map_or_else(|| "validator".into(), |n| format!("s{n}"))
}

fn failure(home: &Path, role: &str) {
    if env::var_os("FIRST_FAILURE").is_some() {
        use std::io::Write;
        let mut calls = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(home.join("roles"))
            .unwrap();
        writeln!(calls, "{role}").unwrap();
        while env::var_os("STALL").is_some() {
            std::thread::park();
        }
        std::process::exit(1);
    }
}
fn answer(role: &str) -> Value {
    let mut answer = if role == "validator" {
        json!({"verdicts":[{"id":"F1","class":"fix","verdict":"CONFIRMED_NEW","reason":"confirmed"}]})
    } else {
        json!({"findings":[{"file":"lib/latin.txt","line":1,"category":"bug","summary":"example","evidence":"line 1"}]})
    };
    if role == "validator" && env::var_os("OVERSIZE").is_some() {
        let mut bytes = vec![0; 75000];
        getrandom::fill(&mut bytes).unwrap();
        answer["verdicts"][0]["reason"] = json!(hex::encode(bytes));
    }
    answer
}
