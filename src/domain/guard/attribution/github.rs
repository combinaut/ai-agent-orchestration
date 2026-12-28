use super::{Denial, GITHUB_WRITE_OPTION, base, patterns};
pub(in crate::domain::guard) fn github_args<'a>(w: &'a [&'a str]) -> Result<&'a [&'a str], Denial> {
    let (exe, args) = w.split_first().ok_or(None)?;
    let mut args = match base(exe) {
        "gh" | "github-write" | "github_write.py" => args,
        "orch" if args.starts_with(&["github", "write"]) => &args[2..],
        name if name.starts_with("python") => match python(args) {
            Ok(rest) => rest,
            Err(true) => return Err(Some(GITHUB_WRITE_OPTION.into())),
            Err(false) => return Err(None),
        },
        _ => return Err(None),
    };
    let wrapper = base(exe) != "gh";
    while let Some((flag, tail)) = args.split_first().filter(|(s, _)| s.starts_with('-')) {
        let name = flag.split('=').next().ok_or(None)?;
        if wrapper && *flag == "--" {
            return Ok(tail);
        }
        if wrapper && name != "--timeout" {
            return Err(github_option(exe, args));
        }
        args = if matches!(*flag, "-R" | "--repo" | "--hostname" | "--timeout") {
            tail.get(1..).ok_or(None)?
        } else {
            tail
        };
    }
    Ok(args)
}
fn github_option(exe: &str, args: &[&str]) -> Denial {
    let help = matches!(base(exe), "orch" | "github-write") && matches!(args, ["-h" | "--help"]);
    (!help).then(|| GITHUB_WRITE_OPTION.into())
}
fn python<'a>(args: &'a [&str]) -> Result<&'a [&'a str], bool> {
    let mut words = args.iter().copied();
    while let Some(a) = words.next() {
        if base(a) == "github_write.py" {
            return Ok(&args[args.len() - words.len()..]);
        }
        if !a.starts_with('-') || patterns::PYTHON_CODE.is_match(a) {
            return Err(false);
        }
        if a == "--check-hash-based-pycs" || patterns::PYTHON_VALUE.is_match(a) {
            words.next();
            continue;
        }
        if a != "--" && !patterns::PYTHON_FLAGS.is_match(a) {
            return Err(words.any(|a| base(a) == "github_write.py"));
        }
    }
    Err(false)
}
