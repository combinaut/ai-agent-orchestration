use super::{Denial, Facts, reasons::SEARCH_ROOT};
use std::path::Path;
pub(super) fn check(f: &dyn Facts, cwd: &Path, name: &str, args: &[&str]) -> Denial {
    let roots = match name {
        "find" => find(args),
        "rg" | "fd" => paths(name, args),
        _ => return None,
    };
    let home = f.home();
    let forbidden = |p: &str| {
        matches!(
            p,
            "/" | "~" | "~/" | "$HOME" | "${HOME}" | "/tmp" | "/private/tmp"
        ) || Path::new(p) == home
    };
    let broad =
        roots.iter().any(|s| forbidden(s)) || roots.is_empty() && forbidden(&cwd.to_string_lossy());
    broad.then(|| SEARCH_ROOT.into())
}
fn find<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut words = args.iter().copied().peekable();
    while let Some(a) =
        words.next_if(|a| matches!(*a, "-H" | "-L" | "-P" | "--" | "-D") || a.starts_with("-O"))
    {
        if a == "-D" {
            words.next();
        }
    }
    words.take_while(|a| !a.starts_with('-')).collect()
}
fn paths<'a>(name: &str, args: &[&'a str]) -> Vec<&'a str> {
    let options = if name == "rg" {
        "-e -f -g -t -T -m -A -B -C -j --regexp --file --glob --iglob --type --type-not --max-count --after-context --before-context --context --threads --max-filesize --pre --pre-glob --replace"
    } else {
        "-e -E -g -t --extension --exclude --glob --type --max-depth --min-depth --size --changed-within --changed-before --owner --exec"
    };
    let mut words = args.iter().copied();
    let mut after = false;
    let mut skip = name != "rg" || !args.contains(&"--files");
    let mut roots = vec![];
    while let Some(a) = words.next() {
        if a == "--" {
            after = true;
        } else if options.split_whitespace().any(|o| a == o) {
            words.next();
        } else if after || !a.starts_with('-') {
            roots.extend((!skip).then_some(a));
            skip = false;
        }
    }
    roots
}
