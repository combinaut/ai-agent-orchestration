use super::{
    HEAD, Path, Stdio, URL, Value, Write,
    fixture::{BASE, DISPUTE, Fixture, OFF, comment, record},
    fs, json,
};
#[path = "approval/citations.rs"]
mod citations;
#[path = "approval/publication.rs"]
mod publication;
pub(super) fn run() {
    citations::citations();
    citations::fresh();
    citations::link();
    citations::dismissed();
    evidence();
    base();
    unavailable();
    live_base();
    piped_gate();
    publication::run();
}
pub(super) fn git(args: &str, d: &Value) {
    if args.contains(" config ") {
        return;
    }
    if d["git_error"] == true || args.contains("--is-ancestor") && d["unrelated"] == true {
        std::process::exit(1)
    }
    if args.contains(" ls-tree ") {
        ls_tree(args, d);
    } else if args.contains(" show ") {
        assert!(args.contains(&format!("{BASE}:.orchestration.toml")));
        println!("[review]\n{OFF}");
    } else if args.contains(" merge-base ") {
        println!("{}", d["merge"].as_str().unwrap_or(BASE));
    } else {
        assert!(args.contains(" rev-parse "));
    }
}
pub(super) fn gh(args: &str, d: &Value, dir: &Path) {
    if args.contains("POST") {
        return publication::write(d, dir);
    }
    if d["offline"] == true {
        std::process::exit(1)
    }
    if args.ends_with("/comments") {
        println!("{}", json!([d["comments"]]));
    } else if args.ends_with("/reviews") {
        println!("{}", json!([d["submitted"]]));
    } else {
        assert!(args.ends_with("/pulls/1"), "{args}");
        println!(
            "{}",
            json!({"head":{"sha":d["headRefOid"]},"base":{"sha":d["baseRefOid"],"ref":"main"},"user":d["author"]})
        );
    }
}
fn gate(f: &Fixture, code: i32) -> String {
    f.run(
        &["sweep", "record", "gate", "--pr", URL, "--head", HEAD],
        code,
    )
}
fn evidence() {
    let mut f = Fixture::new();
    let text = gate(&f, 1);
    assert!(
        text.starts_with("RECORD_COMMENT 7\n") && text.contains("undisputed: 7/F"),
        "{text}"
    );
    let mut data = record();
    data["items"][0]["class"] = json!("nit");
    data["open_fix"] = json!(0);
    f.data["comments"]
        .as_array_mut()
        .unwrap()
        .push(comment(8, "me", &data));
    let pass = format!(
        "RECORD_COMMENT 8\nRECORD_ID {}\nOK: the sweep of {HEAD} allows APPROVE\n",
        hash(&data)
    );
    assert_eq!(gate(&f, 0), pass);
    f.data["title"] = json!("edited");
    f.data["body"] = json!("changed");
    assert_eq!(gate(&f, 0), pass);
    data["runtime"] = json!("invalid");
    f.data["comments"] = json!([comment(9, "me", &data)]);
    assert!(gate(&f, 1).contains("full sweep record"));
}
fn base() {
    let mut f = Fixture::new();
    f.data["unrelated"] = json!(true);
    assert!(gate(&f, 1).contains("not an ancestor"));
    f.data["unrelated"] = json!(false);
    f.data["merge"] = json!(HEAD);
    assert!(gate(&f, 1).contains("base changed"));
    f.data["policy"] = json!(OFF);
    assert!(gate(&f, 0).contains("SWEEP_DISABLED"));
    f.data["policy"] = json!("");
    f.data["comments"] = json!([]);
    f.env.push(("ORCH_REVIEW_FINALIZE_COMMANDS", String::new()));
    fs::write(
        f.root.path().join(".orchestration.toml"),
        format!("[review]\n{OFF}"),
    )
    .unwrap();
    assert!(gate(&f, 1).contains("no full"));
    publication::reject(&f, 1);
}
fn unavailable() {
    for key in ["offline", "git_error", "baseRefOid"] {
        let mut f = Fixture::new();
        f.data[key] = json!(true);
        assert!(gate(&f, 2).contains("cannot check"));
        publication::reject(&f, 2);
    }
}

fn live_base() {
    let mut f = Fixture::new();
    for (sha, status) in [(HEAD.to_owned(), 1), ("f".repeat(40), 2)] {
        f.data["live"] = json!(sha);
        f.data["baseRefOid"] = json!(sha);
        f.data["merge"] = json!(sha);
        publication::reject(&f, status);
        assert!(f.calls().contains(&format!("ls-tree --name-only {sha}")));
    }
}
fn piped_gate() {
    use std::io::Read;
    let f = Fixture::new();
    let (mut reader, writer) = std::io::pipe().unwrap();
    let result = f
        .command(&["sweep", "record", "gate", "--pr", URL, "--head", HEAD])
        .stdout(writer.try_clone().unwrap())
        .stderr(writer)
        .status()
        .unwrap();
    assert_eq!(result.code(), Some(1));
    let mut text = String::new();
    reader.read_to_string(&mut text).unwrap();
    assert!(
        text.contains("RECORD_REUSABLE") && text.lines().last().unwrap().starts_with("ERROR:"),
        "{text}"
    );
}

fn ls_tree(args: &str, d: &Value) {
    if let Some(sha) = d["live"].as_str() {
        assert!(args.contains(sha));
        if sha != HEAD {
            std::process::exit(1);
        }
        return;
    }

    assert!(args.contains(BASE));
    if d["policy"] == OFF {
        println!(".orchestration.toml");
    }
}

pub(super) fn hash(data: &Value) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data.to_string()))
}
