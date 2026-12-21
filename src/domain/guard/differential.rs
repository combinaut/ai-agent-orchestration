use super::tests::{FIXTURE, denial};
use proptest::{prelude::*, strategy::ValueTree, test_runner::TestRunner};
use std::{
    path::Path,
    process::{Command, Stdio},
};

fn commands() -> impl Strategy<Value = String> {
    let prefix = prop::sample::select(vec![
        "",
        "env ",
        "sudo -u user ",
        "true && ",
        "timeout 5 ",
        "command ",
        "nice -n 2 ",
    ]);
    let action = prop_oneof![
        "(pi|agy|cursor-agent) (--help|--model local|--version|hello)",
        "git commit -m '(Generated using Codex|fix [a-z]{1,20})'",
        r"git push (origin|test\.wiki\.git|test.wiki.git) (main|HEAD:master|fix-[a-z]{1,12})",
        "(pgrep -f|ps aux \\| grep) (vite|ruby|worker) (\\| xargs kill|\\| wc -l)",
        "(rg --files|find|fd query) (/tmp|/|docs|src|[a-z]{1,10})",
        "(echo|printf) '(hello|pkill -f node|pi --version)' (\\| sh|\\| cat)",
        "herdr agent start [a-z]{1,10} --kind (pi|codex|gemini) -- (--help|--yolo)",
    ];
    (
        prefix,
        action,
        prop::sample::select(vec!["", " 2>&1", "; true", " # text"]),
    )
        .prop_map(|(p, a, s)| format!("{p}{a}{s}"))
}

#[test]
fn random_commands_match_python() {
    let mut runner = TestRunner::default();
    let strategy = commands();
    let corpus: Vec<_> = (0..256)
        .map(|_| strategy.new_tree(&mut runner).unwrap().current())
        .collect();
    let mut child = Command::new("python3")
        .args([
            "-I",
            "-S",
            "-c",
            r"
import json,runpy,sys
guard=runpy.run_path('hooks/guard-bash.py')
print(json.dumps([guard['evaluate'](cmd, '/fixture/isolated') for cmd in json.load(sys.stdin)]))
",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &corpus).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let expected: Vec<Option<String>> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(expected.len(), corpus.len());
    for (cmd, want) in corpus.iter().zip(expected) {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/fixture/isolated")),
            want,
            "{cmd}"
        );
    }
}

#[test]
fn approved_denials() {
    let corpus: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../../../tests/guard/approved.json")).unwrap();
    for (kind, commands) in corpus {
        let expected = match kind.as_str() {
            "unreadable" => {
                Some("Cannot tokenize the shell command safely. Simplify it and retry.")
            }
            "kill" => Some(super::BROAD_KILL),
            "push" => Some(super::reasons::PUSH),
            "search" => Some(super::SEARCH_ROOT),
            "allow" => None,
            _ => panic!("unknown group {kind}"),
        };
        check_commands(&commands, expected);
    }
}

fn check_commands(commands: &[String], expected: Option<&str>) {
    for cmd in commands {
        let actual = denial(&FIXTURE, cmd, Path::new("/fixture/isolated"));
        assert_eq!(actual.as_deref(), expected, "{cmd}");
    }
}
