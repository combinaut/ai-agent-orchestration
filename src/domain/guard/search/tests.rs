use super::super::tests::{FIXTURE, denial};
use super::*;

#[test]
fn root_spellings() {
    check_cases(&[
        ("/fixture/repo", "rg x /", true),
        ("/fixture/repo", "rg x /.", true),
        ("/fixture/repo", "rg x //", true),
        ("/fixture/repo", "rg x /Users", true),
        ("/fixture/repo", "rg x $HOME/", true),
        ("/fixture/repo", "rg x /Volumes", true),
        ("/fixture/repo", "rg x $HOME", true),
        ("/fixture/repo", "rg x ~", true),
        ("/fixture/repo", "rg x /fixture/home", true),
        ("/fixture/repo", "rg x /Users/", true),
        ("/fixture/repo", "rg x /Volumes/", true),
        ("/fixture/repo", "rg x ${HOME}/", true),
        ("/fixture/repo", "rg x ~/", true),
        ("/fixture/repo", "rg x /fixture/home/", true),
        ("/fixture/repo", "rg x ../..", true),
    ]);
}

#[test]
fn working_directory() {
    check_cases(&[
        ("/fixture/home", "find .", true),
        ("/fixture/home", "rg x .", true),
        ("/fixture/home", "find", true),
        ("/fixture/home", "rg x", true),
        ("/fixture/home", "fd x", true),
        ("/", "find .", true),
        ("/", "rg x .", true),
        ("/", "find", true),
        ("/", "rg x", true),
        ("/", "fd x", true),
    ]);
}

#[test]
fn rg_options() {
    check_cases(&[
        ("/fixture/repo", "rg -e x /", true),
        ("/fixture/repo", "rg --regexp x /", true),
        ("/fixture/repo", "rg -f p.txt /", true),
        ("/fixture/repo", "rg --file p.txt /", true),
        ("/fixture/repo", "rg --sort path '~' docs", false),
        ("/fixture/repo", "rg -M 200 / src", false),
        ("/fixture/repo", "rg / src", false),
        ("/fixture/repo", "rg '~' docs", false),
        ("/fixture/repo", "rg --regexp=x /", true),
        ("/fixture/repo", "rg --file=p.txt /", true),
        ("/fixture/repo", "rg -ex /", true),
        ("/fixture/repo", "rg -fp.txt /", true),
        ("/fixture/repo", "rg --files /", true),
        ("/fixture/repo", "rg -ie x /", true),
        ("/fixture/repo", "rg -e / docs", false),
        ("/fixture/repo", "rg -f / docs", false),
        ("/fixture/repo", "rg -d 2 / src", false),
        ("/fixture/repo", "rg --sortr path / src", false),
        ("/fixture/repo", "rg --type-add foo:*.rs / src", false),
        ("/fixture/repo", "rg -E utf-8 / src", false),
        ("/fixture/repo", "rg --color never / src", false),
        ("/fixture/repo", "rg --colors match:fg:red / src", false),
        ("/fixture/repo", "rg --engine auto / src", false),
        ("/fixture/repo", "rg --path-separator : / src", false),
    ]);
}

#[test]
fn fd_paths_and_pattern() {
    check_cases(&[
        ("/fixture/repo", "fd --search-path /", true),
        ("/fixture/repo", "fd --base-directory / x", true),
        ("/fixture/repo", "fd x /", true),
        ("/fixture/repo", "fd /", false),
        ("/fixture/repo", "fd x .", false),
        ("/fixture/repo", "fd --search-path=/", true),
        ("/fixture/repo", "fd --base-directory=/ x", true),
        (
            "/fixture/repo",
            "fd --base-directory /fixture/home/src x ..",
            true,
        ),
        ("/fixture/repo", "fd / docs", false),
        ("/fixture/repo", "fd x /private/tmp", false),
        (
            "/fixture/repo",
            "fd --base-directory /fixture/home/src x .",
            false,
        ),
    ]);
}

#[test]
fn find_options() {
    check_cases(&[
        ("/fixture/repo", "find / -name x", true),
        ("/fixture/repo", "find -x / -name x", true),
        ("/fixture/repo", "find -E / -name x", true),
        ("/fixture/repo", "find -X / -name x", true),
        ("/fixture/repo", "find -d / -name x", true),
        ("/fixture/repo", "find -f / -name x", true),
        ("/fixture/repo", "find -s / -name x", true),
        ("/fixture/repo", "find -H / -name x", true),
        ("/fixture/repo", "find -L / -name x", true),
        ("/fixture/repo", "find -f /", true),
    ]);
}

#[test]
fn scoped_searches() {
    check_cases(&[
        ("/fixture/repo", "find /tmp -name '*.log' -mmin -5", false),
        ("/fixture/repo", "rg x /tmp", false),
        ("/fixture/repo", "rg x /private/tmp", false),
        ("/fixture/repo", "rg x src", false),
        ("/fixture/repo", "find /tmp -name x", false),
        ("/fixture/repo", "rg x ~/docs", false),
        ("/fixture/repo", "rg x $HOME/src", false),
        ("/fixture/repo", "rg x ${HOME}/src", false),
        ("/fixture/repo", "rg x /fixture/home/src", false),
    ]);
}

#[test]
fn home_directory_changes() {
    check_cases(&[
        ("/fixture/home", "cd \"$HOME\" && rg foo", true),
        ("/fixture/home", "cd $HOME && rg foo", true),
        ("/fixture/home", "cd ${HOME} && fd foo", true),
        ("/fixture/home", "cd \"${HOME}\" && fd foo", true),
        ("/fixture/home", "cd $HOME/// && rg foo", true),
        ("/fixture/home", "cd \"${HOME}/\" && fd foo", true),
    ]);
}

#[test]
fn directory_change_boundaries() {
    check_cases(&[
        ("/fixture/home", "cd nope; rg foo", true),
        ("/fixture/home", "cd nope\nrg foo", true),
        ("/fixture/home", "cd nope || rg foo", true),
        ("/fixture/home", "[ -d x ] && cd x; rg foo", true),
        ("/fixture/home", "cd nope | rg foo", true),
        ("/fixture/home", "cd nope & rg foo", true),
        ("/fixture/home", "cd nope && true; rg foo", true),
        ("/fixture/repo", "cd nope; rg foo", false),
    ]);
}

#[test]
fn unknown_directory() {
    check_cases(&[
        ("/fixture/home", "git clone u r && cd r && rg foo .", false),
        ("/fixture/home", "cd nope && rg foo", false),
        ("/fixture/home", "cd nope && rg foo ~", true),
        ("/fixture/home", "cd nope && rg foo $HOME", true),
        ("/fixture/home", "cd nope && rg foo /", true),
        ("/fixture/home", "(cd nope) && rg foo .", true),
        (
            "/fixture/home",
            "cd nope && cd /fixture/home && rg foo .",
            true,
        ),
        (
            "/fixture/home",
            "cd nope && (cd /fixture/home) && rg foo .",
            false,
        ),
    ]);
}

mod options;

fn check_cases(cases: &[(&str, &str, bool)]) {
    let mut failures = Vec::new();
    for &(cwd, command, blocked) in cases {
        let actual = denial(&FIXTURE, command, Path::new(cwd));
        if actual.as_deref() != blocked.then_some(SEARCH_ROOT) {
            failures.push(format!("{cwd} {command}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
