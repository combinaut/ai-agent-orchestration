use super::check_cases;

#[test]
fn fd_glob() {
    check_cases(&[
        ("/fixture/repo", "fd -Hg '*.md' ~", true),
        ("/fixture/repo", "fd -HIg '*.md' ~", true),
        ("/fixture/repo", "fd -Ig '*.md' /", true),
        ("/fixture/repo", "fd -g '*.md' ~", true),
        ("/fixture/repo", "fd --glob '*.md' ~", true),
        ("/fixture/home", "fd -Hg '*.md' Projects", false),
    ]);
}

#[test]
fn fd_base() {
    check_cases(&[
        (
            "/fixture/repo",
            "fd --base-directory ~ x --search-path src",
            false,
        ),
        ("/fixture/repo", "fd --base-directory ~ foo Projects", false),
        ("/fixture/repo", "fd --base-directory / x tmp", false),
        ("/fixture/repo", "fd -C/ x tmp", false),
        ("/fixture/repo", "fd -C ~ foo", true),
        ("/fixture/repo", "fd -C~ foo", true),
        ("/fixture/repo", "fd -C / x .", true),
    ]);
}

#[test]
fn fd_exec() {
    check_cases(&[
        ("/fixture/home/Projects", "fd -e md -x cp {} ..", false),
        ("/fixture/home/Projects", "fd -e md -X cp {} ..", false),
        ("/fixture/home/Projects", "fd -e md --exec cp {} ..", false),
        (
            "/fixture/home/Projects",
            "fd -e md --exec-batch cp {} ..",
            false,
        ),
        ("/fixture/repo", "fd x / -x echo {}", true),
        ("/fixture/repo", "fd x src -x echo /", false),
        ("/fixture/repo", "fd -Hx echo /", false),
        ("/fixture/repo", "fd x -x echo {} \\; --search-path /", true),
    ]);
}

#[test]
fn rg_values() {
    check_cases(&[
        ("/", "rg --ignore-file rules x", true),
        ("/", "rg --max-depth 2 x", true),
        ("/fixture/repo", "rg -r x / src", false),
        ("/fixture/repo", "rg foo -r / src", false),
        ("/fixture/repo", "rg -r replacement / src", false),
    ]);
}

#[test]
fn fd_values() {
    check_cases(&[
        ("/fixture/home", "fd --newer 1d . Projects", false),
        ("/fixture/home", "fd -d 2 . Projects", false),
        ("/fixture/home", "fd -t d -d 2 . Projects", false),
        ("/fixture/home", "fd --max-results 5 . Projects", false),
        ("/fixture/home", "fd -d 3 . /fixture/home/Projects/x", false),
        ("/fixture/home", "fd -S 2k . Projects", false),
        ("/fixture/home", "fd -j 2 . Projects", false),
        ("/fixture/home", "fd -c never . Projects", false),
        ("/fixture/home", "fd -o user . Projects", false),
        ("/", "fd -d 2 . tmp", false),
    ]);
}

#[test]
fn fd_long_values() {
    check_cases(FD_LONG_VALUES);
}

const FD_LONG_VALUES: &[(&str, &str, bool)] = &[
    ("/fixture/home", "fd --and value . Projects", false),
    ("/fixture/home", "fd --max-depth value . Projects", false),
    ("/fixture/home", "fd --min-depth value . Projects", false),
    ("/fixture/home", "fd --exact-depth value . Projects", false),
    ("/fixture/home", "fd --exclude value . Projects", false),
    ("/fixture/home", "fd --type value . Projects", false),
    ("/fixture/home", "fd --extension value . Projects", false),
    ("/fixture/home", "fd --size value . Projects", false),
    (
        "/fixture/home",
        "fd --changed-within value . Projects",
        false,
    ),
    (
        "/fixture/home",
        "fd --changed-before value . Projects",
        false,
    ),
    ("/fixture/home", "fd --owner value . Projects", false),
    ("/fixture/home", "fd --format value . Projects", false),
    ("/fixture/home", "fd --batch-size value . Projects", false),
    ("/fixture/home", "fd --ignore-file value . Projects", false),
    ("/fixture/home", "fd --color value . Projects", false),
    (
        "/fixture/home",
        "fd --ignore-contain value . Projects",
        false,
    ),
    ("/fixture/home", "fd --threads value . Projects", false),
    (
        "/fixture/home",
        "fd --path-separator value . Projects",
        false,
    ),
];

#[test]
fn rg_long_values() {
    check_cases(RG_LONG_VALUES);
}

const RG_LONG_VALUES: &[(&str, &str, bool)] = &[
    ("/", "rg --in value x", true),
    ("/", "rg --in0 value x", true),
    ("/", "rg --pre value x", true),
    ("/", "rg --pre-glob value x", true),
    ("/", "rg --dfa-size-limit value x", true),
    ("/", "rg --encoding value x", true),
    ("/", "rg --engine value x", true),
    ("/", "rg --max-bytes value x", true),
    ("/", "rg --max-count value x", true),
    ("/", "rg --regex-size-limit value x", true),
    ("/", "rg --threads value x", true),
    ("/", "rg --glob value x", true),
    ("/", "rg --glob-not value x", true),
    ("/", "rg --iglob value x", true),
    ("/", "rg --max-filesize value x", true),
    ("/", "rg --type value x", true),
    ("/", "rg --type-not value x", true),
    ("/", "rg --type-add value x", true),
    ("/", "rg --type-clear value x", true),
    ("/", "rg --after-context value x", true),
    ("/", "rg --before-context value x", true),
    ("/", "rg --color value x", true),
    ("/", "rg --colors value x", true),
    ("/", "rg --context value x", true),
    ("/", "rg --context-separator value x", true),
    ("/", "rg --field-context-separator value x", true),
    ("/", "rg --field-match-separator value x", true),
    ("/", "rg --hostname-bin value x", true),
    ("/", "rg --hyperlink-format value x", true),
    ("/", "rg --max-columns value x", true),
    ("/", "rg --path-separator value x", true),
    ("/", "rg --replace value x", true),
    ("/", "rg --sort value x", true),
    ("/", "rg --sortr value x", true),
    ("/", "rg --generate value x", true),
];
