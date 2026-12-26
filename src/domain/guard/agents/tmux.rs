pub(super) fn tmux_keys<'a>(mut args: &'a [&'a str]) -> &'a [&'a str] {
    while let Some((flag, rest)) = args.split_first().filter(|(s, _)| s.starts_with('-')) {
        args = match *flag {
            "--" => return rest,
            "-t" | "-N" => rest.get(1..).unwrap_or_default(),
            _ => rest,
        };
    }
    args
}
