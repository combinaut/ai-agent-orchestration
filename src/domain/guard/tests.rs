mod push;
use super::*;
use flate2::read::GzDecoder;
use serde_json::Value;
use std::sync::LazyLock;
pub(crate) static DATA: LazyLock<Value> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../tests/guard/cases.json.gz");
    serde_json::from_reader(GzDecoder::new(&bytes[..])).unwrap()
});
pub(crate) struct Snapshot {
    expired: bool,
}
pub(crate) const FIXTURE: Snapshot = Snapshot { expired: false };
fn key(p: &Path) -> String {
    p.components()
        .fold(PathBuf::new(), |mut path, c| {
            if c == std::path::Component::ParentDir {
                path.pop();
            } else {
                path.push(c);
                resolve(&mut path);
            }
            path
        })
        .to_string_lossy()
        .into_owned()
}
impl Facts for Snapshot {
    fn home(&self) -> PathBuf {
        "/fixture/home".into()
    }
    fn variable(&self, k: &str) -> Option<String> {
        (k == "HOME").then(|| "/fixture/home".into())
    }
    fn expired(&self) -> bool {
        self.expired
    }
    fn directory(&self, p: &Path) -> Option<PathBuf> {
        let app = matches!(p.to_str()?, "/fixture/isolated/app" | "/fixture/other/app");
        if p == Path::new("/agy/repo/.git/worktrees") || app {
            return Some(p.into());
        }
        DATA[0][4].get(key(p))?.as_str().map(PathBuf::from)
    }
    fn file(&self, p: &Path, limit: u64) -> Content {
        if p == Path::new("/fixture/exact-message") {
            return Content::Text("x".repeat(1_048_576));
        }
        match DATA[0][2].get(key(p)) {
            Some(Value::String(s)) => Content::Text(
                String::from_utf8_lossy(
                    &s.as_bytes()[..s.len().min(usize::try_from(limit).unwrap())],
                )
                .into_owned(),
            ),
            Some(_) => Content::Special,
            None => Content::Missing,
        }
    }
    fn git(&self, cwd: &Path, opts: &[&str], args: &[&str]) -> String {
        let dir = key(cwd);
        if dir == "/fixture/other" && args == ["symbolic-ref", "--quiet", "--short", "HEAD"] {
            return "main".into();
        }
        if cwd.starts_with("/fixture/isolated") && args == ["rev-parse", "--show-toplevel"] {
            return "/fixture/isolated".into();
        }
        if dir.starts_with("/agy/") {
            return agy_git(&dir, args);
        }
        let resolved = DATA[0][4][&dir].as_str().unwrap_or(&dir);
        let query = [&[resolved][..], opts, args].concat().join("\t");
        DATA[0][3][query].as_str().unwrap_or_default().into()
    }
    fn big(&self, root: &Path) -> Result<bool, String> {
        Ok(DATA[0][2][key(&root.join(".orchestration.toml"))]
            .as_str()
            .is_some_and(|s| s.contains("big_repo = true")))
    }
}
#[test]
fn policy_table() {
    let mut failures = vec![];
    for row in DATA[0][0].as_array().unwrap() {
        let cmd = row[1].as_str().unwrap();
        let dir = Path::new(row[2].as_str().unwrap());
        let reason = row[3].as_u64().unwrap();
        let want = &DATA[0][1][usize::try_from(reason).unwrap()];
        let got = denial(&FIXTURE, cmd, dir).unwrap_or_default();
        if let Some(reason) = unreadable_script(&row[0]) {
            assert_eq!(*want, "", "{cmd}");
            assert_eq!(got, reason, "{cmd}");
            continue;
        }
        if *want != got {
            let id = DATA[0][1]
                .as_array()
                .unwrap()
                .iter()
                .position(|v| *v == got);
            failures.push(format!(
                "{} {reason}->{id:?} {:.120?}",
                row[0],
                cmd.chars().take(120).collect::<String>()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn agy_git(dir: &str, args: &[&str]) -> String {
    let linked = dir == "/agy/linked";
    match args {
        ["symbolic-ref", ..] => if linked { "main" } else { "feature" }.into(),
        ["rev-parse", "--absolute-git-dir"] if linked => "/agy/repo/.git/worktrees/linked".into(),
        ["rev-parse", "--absolute-git-dir" | "--git-common-dir"] => "/agy/repo/.git".into(),
        _ => String::new(),
    }
}

fn resolve(path: &mut PathBuf) {
    if let Some(target) = DATA[0][4][path.to_string_lossy().as_ref()].as_str() {
        *path = target.into();
    }
}
#[test]
fn script_scan_deadline() {
    let expired = Snapshot { expired: true };
    let reason = denial(&expired, "echo hi | sh", Path::new("/fixture/repo")).unwrap();
    assert!(reason.contains("budget exhausted"));
    assert!(denial(&expired, "echo hi | cat", Path::new("/fixture/repo")).is_none());
}
#[test]
fn option_values_and_process_filters() {
    let dir = Path::new("/fixture/isolated");
    for &(cmd, want) in CASES {
        assert_eq!(denial(&FIXTURE, cmd, dir).as_deref(), want, "{cmd}");
    }
}
const CASES: &[(&str, Option<&str>)] = &[
    (
        "true && git push test\u{feff}wiki`git HEAD:master; true",
        None,
    ),
    ("git push --repo origin master", Some(reasons::PUSH)),
    ("git push -o main origin feature", None),
    ("git push --exec main origin feature", None),
    ("git push --repo test.wiki.git main", None),
    ("git push origin HEAD:mai?", Some(reasons::PUSH)),
    ("git push --push-option main origin feature", None),
    ("ps -p 42 -o command | grep node | xargs kill", None),
    ("ps -p42 -f | grep vite | xargs kill", None),
    (
        "ps --pid=42 --format=command | grep node | xargs kill",
        None,
    ),
    (
        "ps aux | grep rails | xargs kill",
        Some(reasons::BROAD_KILL),
    ),
    ("killall -v myapp", None),
    (
        "herdr agent start worker --kind codex -- --model --yolo",
        None,
    ),
    (
        "herdr agent start worker --kind codex -- --cd deepseek",
        None,
    ),
    (
        "herdr agent start worker --kind codex -- --model model --yolo",
        Some(reasons::CODEX),
    ),
    ("git commit -F/fixture/message.txt", Some(reasons::ATTR)),
    ("git commit -amF /fixture/message.txt", Some(reasons::ATTR)),
    ("git commit -m \"Generated using Codex", Some(reasons::ATTR)),
];
pub(crate) fn denial(f: &dyn Facts, cmd: &str, dir: &Path) -> Denial {
    evaluate(f, cmd, dir).err().map(|e| e.to_string())
}

fn unreadable_script(name: &Value) -> Option<&'static str> {
    match name.as_str()? {
        "piped file without a kill"
        | "cat of a missing dash file"
        | "wrapper alone piped to a shell"
        | "cat of standard input"
        | "cat of a file of 64 KB or more"
        | "written clean script read by cat" => Some(UNKNOWN_INPUT),
        "binary file holding the words" | "FIFO as the script" => {
            Some("Cannot read the shell script safely.")
        }
        _ => None,
    }
}
