pub(crate) const REFUSAL: &str =
    "orch github poll accepts only reads. Use orch github write for writes.";

pub(crate) fn read_only(args: &[&str]) -> bool {
    if let ["api", rest @ ..] = args {
        return api(rest);
    }
    if args.iter().any(|arg| {
        matches!(
            arg.split('=').next(),
            Some("--web" | "-w" | "--checkout" | "--download")
        )
    }) {
        return false;
    }
    matches!(
        args,
        ["pr", "view" | "list" | "status" | "checks" | "diff", ..]
            | ["issue", "view" | "list" | "status", ..]
            | ["repo", "view" | "list" | "status", ..]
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
            | ["variable" | "secret", "list", ..]
    )
}

#[derive(Default)]
struct Api<'a> {
    endpoint: Option<&'a str>,
    method: Option<&'a str>,
    fields: bool,
    query: Option<&'a str>,
}

fn api(args: &[&str]) -> bool {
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
        if !request.accept(flag, value) {
            return false;
        }
    }
    match request.endpoint {
        None => false,
        Some("graphql") => {
            request.query.is_some_and(query)
                && matches!(request.method, None | Some("POST" | "GET"))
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
    fn accept(&mut self, flag: &str, value: &'a str) -> bool {
        match flag {
            "-X" | "--method" if self.method.is_none() => self.method = Some(value),
            "-f" | "--raw-field" | "-F" | "--field" => return self.field(flag, value),
            "-H" | "--header" | "-q" | "--jq" | "-t" | "--template" | "--hostname" | "-p"
            | "--preview" | "--cache" => (),
            _ => return false,
        }
        true
    }

    fn field(&mut self, flag: &str, value: &'a str) -> bool {
        self.fields = true;
        let Some((key, data)) = value.split_once('=') else {
            return false;
        };
        if key != "query" {
            return !key.starts_with("query[");
        }
        if self.query.is_some() || matches!(flag, "-F" | "--field") && data.starts_with('@') {
            return false;
        }
        self.query = Some(data);
        true
    }
}

fn query(text: &str) -> bool {
    let mut names = text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|s| !s.is_empty());
    let first = names.next();
    (text.trim_start().starts_with('{') || matches!(first, Some("query" | "fragment")))
        && first != Some("mutation")
        && !names.any(|name| name == "mutation")
}
