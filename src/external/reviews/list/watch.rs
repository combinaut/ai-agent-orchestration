use super::{Client, Read, Result, Scope, error, ledger, list, now, records};
use crate::domain::reviews::{gate::field, list::watch};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    path::Path,
    time::Duration,
};
fn departure(api: &Read<'_>, url: &str, me: &str) -> Result<Option<&'static str>> {
    let query = include_str!("departure.graphql");
    let reply = api.json(&[
        "api",
        "graphql",
        "-f",
        &format!("query=\n{}", query.trim_end()),
        "-f",
        &format!("url={url}"),
        "-f",
        &format!("me={me}"),
    ]);
    let data = match reply {
        Err(e) if e.to_string().contains("Could not resolve to a") => return Ok(None),
        other => other?,
    };
    let mut pr = data["data"]["resource"].clone();
    if pr.is_null() {
        return Ok(None);
    }
    if !matches!(field(&pr, "state"), "OPEN" | "MERGED" | "CLOSED") {
        return Err(error("PR lookup returned invalid state"));
    }
    pr["url"] = json!(url);
    let saved = if pr["state"] == "OPEN" {
        ledger::load()?
    } else {
        Value::Null
    };
    Ok(watch::departure(&pr, me, &saved))
}
fn departures(
    mut lookup: impl FnMut(&str) -> Result<Option<&'static str>>,
    before: &Value,
    after: &mut Value,
    lines: &mut Vec<String>,
) {
    for (index, (url, old)) in watch::missing(before, after).into_iter().enumerate() {
        if index >= 10 {
            after[url] = old.clone();
            continue;
        }
        let title = field(old, "title");
        let misses = old["misses"].as_u64().unwrap_or(0).saturating_add(1);
        match lookup(url) {
            Err(e) => {
                after[url] = old.clone();
                lines.push(format!("READFAIL departure {url} — {title}: {e}"));
            }
            Ok(Some("requested")) => {
                after[url] = old.clone();
                after[url]["misses"] = json!(0);
            }
            Ok(None) if misses < 5 => {
                after[url] = old.clone();
                after[url]["misses"] = json!(misses);
            }
            Ok(None | Some("cleared")) => lines.push(format!(
                "cleared: {url} — {title} (no longer requesting you)"
            )),
            Ok(Some(status)) => lines.push(format!("{status}: {url} — {title}")),
        }
    }
}
fn cycle(client: &Client, scope: &Scope, before: &mut Option<Value>) -> Result<()> {
    let api = Read {
        client,
        deadline: Some(now().after(120.)),
    };
    let (entries, me) = api.fetch(scope)?;
    let mut after = list::snapshot(&entries, &me);
    let mut lines = vec![];
    if let Some(was) = before {
        lines.extend(entries.iter().filter_map(|entry| {
            let url = field(entry, "url");
            watch::event(url, &was[url], &mut after[url])
        }));
        departures(|url| departure(&api, url, &me), was, &mut after, &mut lines);
    }
    if api.deadline.is_some_and(|end| end.left(now()) <= 0.) {
        return Err(error("PR watch cycle timed out after 120s"));
    }
    records::save(&ledger::snapshot(&scope.query)?, &after)?;
    if !lines.is_empty() {
        lines.push(watch::counts(&after));
        println!("{}", lines.join("\n"));
        io::stdout().flush()?;
    }
    *before = Some(after);
    Ok(())
}
pub(crate) fn run(client: &Client, scope: &Scope, interval: u64) -> Result<()> {
    records::create(&ledger::folder()?)?;
    let mut before = ledger::read(&ledger::snapshot(&scope.query)?)?;
    let mut fails = 0u32;
    loop {
        let delay = match cycle(client, scope, &mut before) {
            Ok(()) => {
                recovered(fails);
                fails = 0;
                interval.max(1)
            }
            Err(e) => {
                let delay = interval.max(1).saturating_mul(1 << fails.min(10)).min(900);
                fails = fails.saturating_add(1);
                println!("PR fetch failing {fails}x in a row: {e}; retry in {delay}s");
                delay
            }
        };
        client.pause(
            std::time::Duration::from_secs(delay).as_secs_f64(),
            now().after(Duration::from_secs(delay).as_secs_f64() + 5.),
        )?;
    }
}
const PREFIXES: [&str; 11] = [
    "new",
    "ready",
    "changed",
    "cleared",
    "merged",
    "closed",
    "now",
    "PR fetch failing",
    "recovered",
    "Traceback",
    "Error",
];
pub(crate) fn events(path: &Path) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let pos = path.as_os_str().to_owned();
    let mut name = pos;
    name.push(".pos");
    let mut n = fs::read_to_string(&name)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let mut current = None;
    let mut offset = 0;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let Ok(file) = File::open(path) else { continue };
        let info = file.metadata()?;
        if current.is_some_and(|ino| ino != info.ino() || offset > info.len()) {
            offset = 0;
            n = 0;
        }
        current = Some(info.ino());
        offset = forward(file, offset, &mut n, Path::new(&name), &mut io::stdout())?;
    }
}
fn recovered(fails: u32) {
    if fails > 0 {
        println!("recovered: PR fetch works again");
    }
}
fn forward(file: File, offset: u64, n: &mut u64, pos: &Path, out: &mut impl Write) -> Result<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut input = BufReader::new(file);
    input.seek(SeekFrom::Start(offset))?;
    let mut skip = if offset == 0 { *n } else { 0 };
    let mut start = offset;
    loop {
        let mut line = String::new();
        let size = input.by_ref().take(1024 * 1024).read_line(&mut line)?;
        if size >= 1024 * 1024 {
            return Err(error("oversized review event"));
        }
        if !line.ends_with('\n') {
            return Ok(start);
        }
        start += size as u64;
        if skip > 0 {
            skip -= 1;
            continue;
        }
        if PREFIXES.iter().any(|s| line.starts_with(s)) {
            out.write_all(line.as_bytes())?;
            out.flush()?;
        }
        *n += 1;
        fs::write(pos, format!("{n}\n"))?;
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
