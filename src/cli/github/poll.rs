use crate::domain::reviews::github::poll::{is_query, read_only};
use std::{borrow::Cow, io::Read};

pub(super) fn arguments(args: &[String]) -> Option<Cow<'_, [String]>> {
    let mut file = None;
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    if !read_only(&words, |index, path| {
        file = Some((index, path.to_owned()));
        true
    }) {
        return None;
    }
    let Some((index, path)) = file else {
        return Some(Cow::Borrowed(args));
    };
    let query = read_query(path.strip_prefix('@')?)?;
    let mut args = args.to_vec();
    if args[index].starts_with("query=") {
        args[index - 1] = "--raw-field".into();
        args[index] = format!("query={query}");
    } else {
        args[index] = format!("--raw-field=query={query}");
    }
    Some(Cow::Owned(args))
}

fn read_query(name: &str) -> Option<String> {
    const LIMIT: u64 = 1024 * 1024;
    if name == "-" || !std::fs::metadata(name).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(name)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= LIMIT && is_query(&text)).then_some(text)
}
