pub(crate) const REFUSAL: &str =
    "orch github poll cannot confirm that this only reads. Use orch github write for writes.";

mod query;
pub(crate) use query::is_query;

pub(crate) fn read_only(args: &[&str], file: impl FnOnce(usize, &str) -> bool) -> bool {
    if let ["api", rest @ ..] = args {
        return api(rest, file);
    }
    if args.iter().any(|arg| blocked_flag(args, arg)) {
        return false;
    }
    matches!(
        args,
        ["pr", "view" | "list" | "status" | "checks" | "diff", ..]
            | ["issue" | "repo", "view" | "list" | "status", ..]
            | ["run", "view" | "list" | "watch", ..]
            | [
                "workflow" | "release" | "gist" | "label" | "project",
                "view" | "list",
                ..
            ]
            | [
                "search",
                "code" | "commits" | "issues" | "prs" | "repos",
                ..
            ]
            | ["auth", "status", ..]
            | ["status", ..]
            | ["ruleset", "view" | "list" | "check", ..]
            | ["variable" | "secret" | "cache" | "org", "list", ..]
            | ["--version"]
    )
}

fn blocked_flag(args: &[&str], arg: &str) -> bool {
    match arg.split('=').next() {
        Some("-w") => !matches!(args, ["run", "list", ..]),
        Some("--web" | "--checkout" | "--download") => true,
        _ => false,
    }
}

#[derive(Default)]
struct Api<'a> {
    endpoint: Option<&'a str>,
    method: Option<&'a str>,
    fields: bool,
    query: Option<&'a str>,
    file: Option<usize>,
}

fn api(args: &[&str], file: impl FnOnce(usize, &str) -> bool) -> bool {
    let mut request = Api::default();
    let mut words = args.iter().copied();
    while let Some(word) = words.next() {
        if matches!(
            word,
            "--paginate" | "--slurp" | "--include" | "-i" | "--silent" | "--verbose"
        ) {
            continue;
        }
        if !word.starts_with('-') && request.endpoint.is_none() {
            request.endpoint = Some(word);
            continue;
        }
        let Some((flag, value)) = option(word, &mut words) else {
            return false;
        };
        if !request.accept(flag, value, args.len() - words.len()) {
            return false;
        }
    }
    match request.endpoint {
        None => false,
        Some("graphql") => {
            matches!(request.method, None | Some("POST" | "GET"))
                && request.query.is_some_and(|text| {
                    if let Some(index) = request.file {
                        file(index, text)
                    } else {
                        is_query(text)
                    }
                })
        }
        Some(_) => request.method == Some("GET") || request.method.is_none() && !request.fields,
    }
}

fn option<'a>(
    word: &'a str,
    words: &mut impl Iterator<Item = &'a str>,
) -> Option<(&'a str, &'a str)> {
    if word.starts_with("--")
        && let Some(pair) = word.split_once('=')
    {
        return Some(pair);
    }
    if word.starts_with('-') && !word.starts_with("--") && word.len() > 2 {
        return word.split_at_checked(2);
    }
    Some((word, words.next()?))
}

impl<'a> Api<'a> {
    fn accept(&mut self, flag: &str, value: &'a str, index: usize) -> bool {
        match flag {
            "-X" | "--method" if self.method.is_none() => self.method = Some(value),
            "-f" | "--raw-field" | "-F" | "--field" => return self.field(flag, value, index),
            "-H" | "--header" | "-q" | "--jq" | "-t" | "--template" | "--hostname" | "-p"
            | "--preview" | "--cache" => (),
            _ => return false,
        }
        true
    }

    fn field(&mut self, flag: &str, value: &'a str, index: usize) -> bool {
        self.fields = true;
        let Some((key, data)) = value.split_once('=') else {
            return false;
        };
        if key != "query" {
            return !key.starts_with("query[");
        }
        if self.query.is_some() {
            return false;
        }
        self.file = (matches!(flag, "-F" | "--field") && data.starts_with('@')).then_some(index);
        self.query = Some(data);
        true
    }
}
