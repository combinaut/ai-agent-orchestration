use super::{git, line, tracked};

#[test]
fn branch_link_encodes_special_characters_and_keeps_slash() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    tracked(d);
    git(d, &["switch", "-q", "-c", "feat/a#b%d+e&f"]);
    git(d, &["config", "branch.feat/a#b%d+e&f.remote", "origin"]);
    git(
        d,
        &[
            "config",
            "branch.feat/a#b%d+e&f.merge",
            "refs/heads/feat/a#b%d+e&f",
        ],
    );
    let text = line(d);
    assert!(
        text.contains("\x1b]8;;https://github.com/test/shop/tree/feat/a%23b%25d%2Be%26f\x07"),
        "{text:?}"
    );
}

#[test]
fn origin_fallback() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    tracked(d);
    for remote in [".", "missing", ""] {
        if remote.is_empty() {
            git(d, &["config", "--unset", "branch.topic.remote"]);
        } else {
            git(d, &["config", "branch.topic.remote", remote]);
        }
        let text = line(d);
        assert!(
            text.contains("https://github.com/test/shop\x07"),
            "{text:?}"
        );
        assert!(!text.contains("/tree/"), "{text:?}");
    }
    git(d, &["config", "branch.topic.remote", "origin"]);
    git(d, &["config", "branch.topic.merge", "refs/tags/v1"]);
    let text = line(d);
    assert!(
        text.contains("github.com/test/shop") && !text.contains("/tree/"),
        "{text:?}"
    );
    git(d, &["switch", "--detach", "-q"]);
    let text = line(d);
    assert!(text.contains("github.com/test/shop") && !text.contains("/tree/"));
    git(d, &["remote", "remove", "origin"]);
    assert!(!line(d).contains("\x1b]8;"));
}
#[test]
fn tracking_mirror() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    tracked(d);
    git(
        d,
        &["remote", "add", "mirror", "git@github.com:other/shop.git"],
    );
    git(d, &["config", "branch.topic.remote", "mirror"]);
    let text = line(d);
    assert!(text.contains("github.com/other/shop/tree/%C3%BC%3Ba"));
    assert!(!text.contains("test/shop"));
}
