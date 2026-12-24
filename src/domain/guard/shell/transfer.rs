use super::Stage;

pub(super) fn address(stage: &Stage) -> Option<String> {
    let (_, url) = transfer(stage)?;
    Some(url.to_owned())
}

impl Stage {
    pub(in crate::domain::guard) fn destinations(&self) -> Vec<&str> {
        let Some((mut paths, url)) = transfer(self) else {
            return Vec::new();
        };
        if paths.is_empty()
            && remote_name(self)
            && let Some((_, name)) = url.rsplit_once('/')
        {
            paths.push(name);
        }
        paths.retain(|path| *path != "-");
        paths
    }
}

fn transfer(stage: &Stage) -> Option<(Vec<&str>, &str)> {
    let (short, long) = match stage.name() {
        "curl" => ('o', "--output"),
        "wget" => ('O', "--output-document"),
        _ => return None,
    };
    let mut paths = Vec::new();
    let mut args = stage.args.iter().skip(1).map(String::as_str);
    let mut address: Option<&str> = None;
    while let Some(arg) = args.next() {
        if stage.name() == "curl" && matches!(arg, "--referer" | "-e" | "--header" | "-H") {
            args.next();
            continue;
        }
        if let Some(value) = destination(arg, short, long) {
            paths.push(output_path(value, &mut args)?);
            continue;
        }
        if let Some(url) = arg.strip_prefix("--url=") {
            address = Some(url);
            continue;
        }
        if !arg.starts_with('-') && !address.is_some_and(|a| a.contains("://")) {
            address = Some(arg);
        }
    }
    Some((paths, address?))
}

fn output_path<'a>(value: &'a str, args: &mut impl Iterator<Item = &'a str>) -> Option<&'a str> {
    if value.is_empty() {
        args.next()
    } else {
        Some(value)
    }
}

fn destination<'a>(arg: &'a str, short: char, long: &str) -> Option<&'a str> {
    if let Some(tail) = arg.strip_prefix(long) {
        return if tail.is_empty() {
            Some(tail)
        } else {
            tail.strip_prefix('=')
        };
    }
    if arg.starts_with("--") {
        return None;
    }
    let (flags, value) = arg.strip_prefix('-')?.split_once(short)?;
    flags
        .chars()
        .all(|c| c.is_ascii_alphabetic())
        .then_some(value)
}

fn remote_name(stage: &Stage) -> bool {
    stage.name() == "wget"
        || stage.args.iter().any(|arg| {
            arg == "--remote-name"
                || arg.starts_with('-') && !arg.starts_with("--") && arg.ends_with('O')
        })
}
