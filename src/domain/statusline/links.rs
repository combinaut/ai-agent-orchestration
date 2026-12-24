use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
#[derive(Default)]
pub(crate) struct Repository {
    pub name: String,
    pub tree: String,
    pub branch: String,
    pub remote: String,
    pub upstream: String,
}
fn address(url: &str) -> Option<(&str, &str)> {
    if let Some((scheme, rest)) = url.split_once("://") {
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit('@').next()?;
        return match scheme {
            "https" => Some((host, path)),
            "ssh" => Some((host.split(':').next()?, path)),
            _ => None,
        };
    }
    let (host, path) = url.split_once(':')?;
    if host.contains('/') {
        return None;
    }
    Some((host.split_once('@').map_or(host, |v| v.1), path))
}
pub(crate) fn web(url: &str) -> Option<String> {
    let (host, path) = address(url)?;
    let host = host.to_ascii_lowercase();
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    if !host.contains('.') || host == "ssh.dev.azure.com" || !path.contains('/') {
        return None;
    }
    if path.starts_with('/') || path.starts_with("~/") || path.contains(['@', ':']) {
        return None;
    }
    let link = format!("https://{host}/{path}");
    link.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._~/:%+-".contains(&b))
        .then_some(link)
}
fn branch(url: &str, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let host = url.strip_prefix("https://")?.split(['/', ':']).next()?;
    let route = match host {
        s if s.contains("gitlab") => "-/tree",
        "bitbucket.org" => "src",
        s if s.contains("github") => "tree",
        _ => return None,
    };
    let encoded = utf8_percent_encode(
        name,
        &const {
            NON_ALPHANUMERIC
                .remove(b'/')
                .remove(b'-')
                .remove(b'.')
                .remove(b'_')
                .remove(b'~')
        },
    );
    Some(format!("{url}/{route}/{encoded}"))
}
pub(super) fn clean(text: &str) -> String {
    text.replace(char::is_control, "\u{fffd}")
}

fn link(label: &str, url: Option<&str>) -> String {
    let label = clean(label);
    match url {
        None => label,
        Some(u) => format!("\x1b]8;;{u}\x07{label}\x1b]8;;\x07"),
    }
}
impl Repository {
    pub(super) fn segment(&self, block: &str) -> Option<String> {
        let url = web(&self.remote);
        let target = url.as_deref().and_then(|u| branch(u, &self.upstream));
        match block {
            "repo" if !self.name.is_empty() => {
                Some(super::paint("33", &link(&self.name, url.as_deref())))
            }
            "worktree" if !self.tree.is_empty() => Some(super::paint(
                "34",
                &format!("\u{f402} {}", link(&self.tree, target.as_deref())),
            )),
            "branch" if self.tree.is_empty() && !self.branch.is_empty() => Some(super::paint(
                "36",
                &format!("\u{e725} {}", link(&self.branch, target.as_deref())),
            )),
            _ => None,
        }
    }
}
#[test]
fn remotes() {
    assert_eq!(
        web("https://me:secret@GitHub.com/a/b.git").as_deref(),
        Some("https://github.com/a/b")
    );
    assert_eq!(web("https://user:tok/en@github.com/acme/proj.git"), None);
    assert_eq!(
        branch("https://gitlab.com/a/b", "ü/a;").as_deref(),
        Some("https://gitlab.com/a/b/-/tree/%C3%BC/a%3B")
    );
}

#[test]
fn plain_addresses() {
    for url in [
        "/srv/a/b",
        "file:///srv/a/b",
        "ftp://example.com/a/b",
        "https://example.com/b",
        "https://example.com/a/pr\x07oj",
        "git@github-work:a/b",
        "https:///a/b",
        "git@ssh.dev.azure.com:v3/org/proj/repo",
        "git@host.example:/srv/a/b",
        "git@host.example:~/a/b",
        "me@work.example/repos:old/proj",
        "./a:b",
        "a/b:c",
        "c:foo",
    ] {
        assert_eq!(web(url), None, "{url}");
    }
}
#[test]
fn host_routes() {
    for (raw, base, route) in [
        ("git@github.com:a/gitlab.git", "github.com/a/gitlab", "tree"),
        ("ssh://git@github.com:22/a/b.git", "github.com/a/b", "tree"),
        ("github.com:a/b", "github.com/a/b", "tree"),
        (
            "https://BitBucket.org:8443/a/b",
            "bitbucket.org:8443/a/b",
            "src",
        ),
        ("https://GitLab.com/a/b", "gitlab.com/a/b", "-/tree"),
        (
            "git@github.company.test:a/b",
            "github.company.test/a/b",
            "tree",
        ),
        (
            "https://org@dev.azure.com/org/proj/_git/repo",
            "dev.azure.com/org/proj/_git/repo",
            "",
        ),
        ("git@git.sr.ht:~user/repo", "git.sr.ht/~user/repo", ""),
        ("git@unknown.test:a/b", "unknown.test/a/b", ""),
    ] {
        let url = web(raw).unwrap();
        assert_eq!(url, format!("https://{base}"));
        let expected = (!route.is_empty()).then(|| format!("{url}/{route}/feat/%C3%BC"));
        assert_eq!(branch(&url, "feat/ü"), expected);
    }
}
#[test]
fn visible_worktree() {
    let mut repo = Repository {
        name: "shop".into(),
        tree: "wt".into(),
        branch: "topic".into(),
        upstream: "main".into(),
        remote: "github.com:a/b".into(),
    };
    let p = super::Prompt(serde_json::json!({"output_style":{"name":"default"}}));
    let blocks = "style,branch,worktree,repo";
    let linked = p.render(blocks, &repo, None);
    assert!(linked.contains("https://github.com/a/b/tree/main\x07wt"));
    assert!(!linked.contains("topic") && !linked.contains("default"));
    repo.remote.clear();
    let plain = p.render(blocks, &repo, None);
    let escape = regex::Regex::new("\x1b]8;;[^\x07]*\x07").unwrap();
    assert_eq!(escape.replace_all(&linked, ""), plain);
}

#[test]
fn control_bytes_are_filtered_from_live_labels() {
    let repo = Repository {
        name: "demo\x1b[2J".into(),
        tree: "wt\x1b[31m".into(),
        branch: "main\x07".into(),
        ..Repository::default()
    };
    let p = super::Prompt(serde_json::json!({}));
    let out = p.render("repo,worktree,branch", &repo, None);
    assert!(
        !out.contains("\x1b[2J") && !out.contains("\x1b[31m") && !out.contains('\x07'),
        "{out:?}"
    );
    assert!(out.contains("demo\u{fffd}[2J"), "{out:?}");
}
