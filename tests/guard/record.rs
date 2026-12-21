use super::{Command, Home, Path, Value, fs, json};
use flate2::{Compression, write::GzEncoder};
use std::{collections::BTreeMap, os::unix::fs::FileTypeExt};

#[test]
#[ignore = "refreshes the checked-in guard fixture"]
fn refresh_fixture() {
    let home = Home::new();
    let data = json!([bash(&home), agy(&home)]);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    serde_json::to_writer(&mut encoder, &data).unwrap();
    let bytes = encoder.finish().unwrap();
    fs::write("tests/guard/cases.json.gz", bytes).unwrap();
}

fn reference(home: &Home, script: &str, root: Option<&Path>) -> String {
    let output = Command::new(&home.python)
        .args([script, "--reference"])
        .args(root)
        .env("ORCH_ENV", "none")
        .env_remove("ORCH_BIG_REPO")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

fn bash(home: &Home) -> Value {
    let root = home.root.join("bash");
    let output = reference(home, "tests/guard-bash.test.py", Some(&root));
    let mut rows = Vec::new();
    let mut reasons = Vec::new();
    let mut git = BTreeMap::new();
    for line in output.lines() {
        if let Some(data) = line.strip_prefix("case ") {
            let [name, command, cwd, reason]: [String; 4] = serde_json::from_str(data).unwrap();
            let index = reason_index(&mut reasons, reason);
            rows.push(json!([name, command, cwd, index]));
        } else if let Some(data) = line.strip_prefix("git ") {
            let (cwd, args, result): (String, Vec<String>, String) =
                serde_json::from_str(data).unwrap();
            git.insert(format!("{cwd}\t{}", args.join("\t")), result);
        }
    }
    assert!(!rows.is_empty() && !git.is_empty());
    let mut tree = Tree::default();
    tree.visit(&root);
    let data = json!([rows, reasons, tree.files, git, tree.dirs]);
    normalize(&data, root.to_str().unwrap(), "/fixture")
}

fn reason_index(reasons: &mut Vec<String>, reason: String) -> usize {
    if let Some(index) = reasons.iter().position(|r| r == &reason) {
        return index;
    }
    let index = reasons.len();
    reasons.push(reason);
    index
}

fn normalize(value: &Value, root: &str, alias: &str) -> Value {
    serde_json::from_str(&value.to_string().replace(root, alias)).unwrap()
}

#[derive(Default)]
struct Tree {
    files: BTreeMap<String, Option<String>>,
    dirs: BTreeMap<String, String>,
}

impl Tree {
    fn visit(&mut self, root: &Path) {
        for entry in fs::read_dir(root).unwrap() {
            self.add(&entry.unwrap().path());
        }
    }

    fn add(&mut self, path: &Path) {
        let key = path.to_str().unwrap().to_owned();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name == ".claude" {
            return;
        }
        let meta = path.metadata().unwrap();
        if name == ".git" || path.extension().is_some_and(|ext| ext == "git") {
            if name == ".git" && meta.is_dir() {
                self.git_directory(path);
            }
            return;
        }
        if meta.is_dir() {
            self.directory(path);
            if !path.is_symlink() {
                self.visit(path);
            }
        } else if meta.file_type().is_fifo() {
            self.files.insert(key, None);
        } else if meta.is_file() {
            let bytes = fs::read(path).unwrap();
            let text = String::from_utf8_lossy(&bytes)
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            self.files
                .insert(key, Some(text.chars().take(1_048_577).collect()));
        }
    }

    fn directory(&mut self, path: &Path) {
        self.dirs.insert(
            path.to_str().unwrap().into(),
            path.canonicalize().unwrap().to_str().unwrap().into(),
        );
    }

    fn git_directory(&mut self, path: &Path) {
        self.directory(path);
        let worktrees = path.join("worktrees");
        if worktrees.is_dir() {
            self.directory(&worktrees);
        }
    }
}

fn agy(home: &Home) -> Value {
    let output = reference(home, "tests/guard-bash-agy.test.py", None);
    let mut events = Vec::new();
    let mut replies = Vec::new();
    for line in output.lines() {
        if let Some(data) = line.strip_prefix("event ") {
            let (root, payload, answer): (String, Value, Value) =
                serde_json::from_str(data).unwrap();
            events.push(normalize(&json!([payload, answer]), &root, "/agy"));
        } else if let Some(data) = line.strip_prefix("reply ") {
            let (code, stdout, stderr, answer): (i32, Vec<u8>, Vec<u8>, Value) =
                serde_json::from_str(data).unwrap();
            replies.push(json!([
                code,
                String::from_utf8_lossy(&stdout),
                String::from_utf8(stderr).unwrap(),
                answer
            ]));
        }
    }
    assert!(!events.is_empty() && !replies.is_empty());
    json!([events, replies])
}
