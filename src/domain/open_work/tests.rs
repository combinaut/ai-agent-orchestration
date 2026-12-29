use super::*;
use crate::domain::agents::{self, Herdr};
use serde_json::{Value, json};
const SAVED: &str = include_str!("../../../tests/fixtures/open_work/open-work.json");
struct Fake;
impl Herdr for Fake {
    fn run(&self, _: &[String]) -> agents::Result<()> {
        unreachable!()
    }
    fn query(&self, args: &[&str]) -> agents::Result<Value> {
        match args[0] {
            "workspace" => Ok(json!({"workspaces":[
            {"workspace_id":"a","label":"One","worktree":{"repo_root":"/r/web"}},
            {"workspace_id":"b","label":"Two","worktree":{"repo_root":"/r/WEB2"}},
            {"workspace_id":"c","worktree":{"repo_root":"/r/lab"}},
            {"workspace_id":"d","tokens":{"owner":"a"},"worktree":{"repo_root":"/r/web","checkout_path":"/r/web"}},
            {"workspace_id":"e","tokens":{"owner":"b"},"worktree":{"repo_root":"/r/WEB2","checkout_path":"/r/WEB2"}},
            {"workspace_id":"g"},{"workspace_id":"h"}
            ]})),
            "pane" => Ok(
                json!({"panes":[{"workspace_id":"g","cwd":"/wt/tools/x/sub"},{"workspace_id":"h","cwd":"/gone"}]}),
            ),
            "agent" => Ok(json!({"agents":[
{"workspace_id":"a","name":"Architect::X","terminal_title_stripped":"One"},
{"workspace_id":"b","name":"Architect::X","terminal_title_stripped":"Two"},
{"workspace_id":"a","name":"Architect::X"},
{"workspace_id":"d","name":"worker"}]})),
            _ => unreachable!(),
        }
    }
}
impl Git for Fake {
    fn query(&self, path: &str, args: &[&str]) -> std::result::Result<String, Failure> {
        let text = match (path, args[0], args.last().copied().unwrap()) {
            ("/gone", _, _) => {
                return Err(failure(
                    "cannot change to '/gone': No such file or directory",
                ));
            }
            (_, "symbolic-ref", _) => "refs/heads/main",
            (_, "rev-parse", "--show-toplevel") => "/wt/tools/x",
            (_, "rev-parse", "--git-common-dir") => "/r/tools/.git",
            ("/r/lab", _, "origin") => "git@gitlab.com:acme/lab.git",
            ("/r/lab", _, "upstream") => unreachable!(),
            ("/r/web", _, "origin") => "git@github.com:acme/web.git",
            ("/r/WEB2", _, "origin") => "https://github.com/ACME/Web",
            ("/r/tools", _, "origin") => "ssh://git@github.com:22/acme/tools.git",
            (_, _, "upstream") => return Err(failure("No such remote")),
            _ => unreachable!(),
        };
        Ok(text.to_owned())
    }
}
fn failure(s: &str) -> Failure {
    Failure {
        code: Some(128),
        detail: s.into(),
    }
}
#[test]
fn first_spelling_and_distinct_clones() {
    let work = load(&Fake, &Fake).unwrap();
    let data = serde_json::to_value(&work).unwrap();
    assert_eq!(data["workspaces"][6]["gone"], true);
    let expected: Found = serde_json::from_str(SAVED).unwrap();
    assert_eq!(discover(&work, &Fake).unwrap().found, expected);
    assert_eq!(owners::branches(&work, &Fake).unwrap().len(), 0);
}
#[test]
fn owner_ambiguity() {
    let architects = owners::architects(&Fake).unwrap();
    assert_eq!(architects.names.len(), 2);
    assert_eq!(architects.names["Two"], "b");
    let mut owners = owners::Owners::default();
    let text = "## Open PRs\nhttps://github.com/Org/Repo/pull/7\nhttps://github.com/Org/Repo/pull/9b\n## Other\nhttps://github.com/Org/Repo/pull/8";
    owners.status("a", text);
    assert_eq!(owners.names.len(), 1);
    assert_eq!(owners.names["org/repo#7"], "a");
    owners.status("b", text);
    owners.status("a", text);
    assert_eq!(owners.names.len(), 0);
}
struct Broken(&'static str);
impl Git for Broken {
    fn query(&self, path: &str, args: &[&str]) -> std::result::Result<String, Failure> {
        if args.last() == Some(&self.0) {
            return Err(failure("Permission denied"));
        }
        Git::query(&Fake, path, args)
    }
}
#[test]
fn unreadable_is_not_absent() {
    assert!(load(&Fake, &Broken("--show-toplevel")).is_err());
    let work = load(&Fake, &Fake).unwrap();
    assert!(discover(&work, &Broken("origin")).is_err());
    let partial = discover(&work, &Broken("upstream")).unwrap();
    assert_eq!(partial.failed.len(), 3);
    assert_eq!(partial.found.repos, ["acme/tools", "ACME/Web"]);
}

#[test]
fn bare_names_require_unambiguous_file_owners() {
    struct Bare;
    impl Herdr for Bare {
        fn name_format(&self) -> agents::name_format::NameFormat {
            agents::name_format::NameFormat::parse("{name}", "::").unwrap()
        }
        fn run(&self, _: &[String]) -> agents::Result<()> {
            unreachable!()
        }
        fn query(&self, _: &[&str]) -> agents::Result<Value> {
            Ok(json!({"agents":[
                {"workspace_id":"d","name":"Ops","tokens":{"role":"worker"}},
                {"workspace_id":"e","name":"ops","terminal_title_stripped":"Ops","tokens":{"role":"architect"}},
                {"workspace_id":"a","name":"tooling","terminal_title_stripped":"Tooling","tokens":{"role":"architect"}},
                {"workspace_id":"b","name":"Tooling"},
                {"workspace_id":"c","name":"Unknown"}
            ]}))
        }
    }
    let owners = owners::architects(&Bare).unwrap();
    assert!(!owners.names.contains_key("Ops"));
    assert!(!owners.names.contains_key("Tooling"));
    assert!(!owners.names.contains_key("Unknown"));
    assert_eq!(owners.names["Architect::Tooling"], "a");
    let dir = tempfile::tempdir().unwrap();
    for name in ["Tooling", "Unknown", "workspace-a"] {
        std::fs::write(
            dir.path().join(format!("{name}.md")),
            format!("## Open PRs\nhttps://github.com/acme/{name}/pull/1"),
        )
        .unwrap();
    }
    let files = crate::external::open_work::statuses(dir.path(), &owners).unwrap();
    assert_eq!(files.names.len(), 1);
    assert_eq!(files.names["acme/workspace-a#1"], "a");
}
