use super::io;
use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, Item, Table};

const RECORD: &str = "# orch values: ";
const LEGACY: &str = include_str!("../../../../../tests/fixtures/sidebar-legacy.toml");

fn digest(path: &str, item: &Item) -> String {
    let mut hash = Sha256::new();
    hash.update(path);
    hash.update([0]);
    hash.update(item.to_string().trim());
    hex::encode(hash.finalize())
}

fn visit(table: &mut Table, path: &str, keep: &mut impl FnMut(&str, &Item) -> bool) {
    table.retain(|key, item| {
        let path = format!("{path}.{key:?}");
        let Some(child) = item.as_table_mut() else {
            return keep(&path, item);
        };
        visit(child, &path, keep);
        !child.is_empty()
    });
}

fn fingerprints(body: &str) -> io::Result<String> {
    let mut doc = body.parse::<DocumentMut>().map_err(io::Error::other)?;
    let mut hashes = Vec::new();
    visit(&mut doc, "", &mut |path, item| {
        hashes.push(digest(path, item));
        true
    });
    Ok(hashes.join(" "))
}

fn legacy(name: &str, body: &str) -> io::Result<String> {
    let sample = LEGACY
        .split_once(&format!("# >>> combinaut.agents {name}\n"))
        .and_then(|(_, tail)| tail.split_once("# <<< combinaut.agents "))
        .ok_or_else(|| io::Error::other("Missing legacy sidebar block"))?
        .0;
    match name {
        "theme" => [sample, "name = \"gruvbox\"", "name = \"gruvbox-light\""]
            .map(fingerprints)
            .into_iter()
            .collect::<io::Result<Vec<_>>>()
            .map(|v| v.join(" ")),
        "palette" => legacy_palette(sample, body),
        _ => fingerprints(sample),
    }
}

fn legacy_palette(sample: &str, body: &str) -> io::Result<String> {
    let slate = sample
        .replace("#291b47", "#172032")
        .replace("#483b70", "#354569");
    let variants = [
        sample,
        &slate,
        "[theme.custom]\nsidebar_bg = \"#f9f5d7\"\nactive_row_bg = \"#ddd8f4\"",
        "[theme.custom]\nsidebar_bg = \"#291b47\"\nactive_row_bg = \"#483b70\"",
        "[theme.custom]\nsidebar_bg = \"#172032\"\nactive_row_bg = \"#354569\"",
    ];
    let current = fingerprints(body)?;
    let mut best = 0;
    let mut common = String::new();
    for variant in variants {
        let hashes = fingerprints(variant)?;
        let matches = hashes
            .split_whitespace()
            .filter(|hash| current.contains(hash))
            .count();
        match matches.cmp(&best) {
            std::cmp::Ordering::Greater => {
                best = matches;
                common = hashes;
            }
            std::cmp::Ordering::Equal => common = shared(&common, &hashes),
            std::cmp::Ordering::Less => (),
        }
    }
    Ok(common)
}

fn shared(left: &str, right: &str) -> String {
    left.split_whitespace()
        .filter(|hash| right.contains(hash))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn personal(name: &str, body: &str, manual: bool) -> io::Result<String> {
    let (hashes, body) = match body
        .split_inclusive('\n')
        .find(|line| line.starts_with(RECORD))
    {
        Some(line) => (line[RECORD.len()..].to_owned(), body.replacen(line, "", 1)),
        None => (legacy(name, body)?, body.to_owned()),
    };
    let mut doc = body.parse::<DocumentMut>().map_err(io::Error::other)?;
    visit(&mut doc, "", &mut |path, item| {
        if manual && path == ".\"name\"" {
            return true;
        }
        let value = digest(path, item);
        !hashes.split_whitespace().any(|hash| hash == value)
    });
    Ok(doc.to_string())
}

pub(super) fn block(name: &str, body: &str) -> io::Result<String> {
    let hashes = fingerprints(body)?;
    Ok(mark(name, body, &hashes))
}

fn mark(name: &str, body: &str, hashes: &str) -> String {
    format!(
        "# >>> combinaut.agents {name}\n{RECORD}{hashes}\n{body}\n# <<< combinaut.agents {name}\n"
    )
}

fn merge(defaults: &mut Table, user: &Table, path: &str, hashes: &mut Vec<String>) {
    for (key, item) in defaults.iter_mut() {
        let path = format!("{path}.{:?}", key.get());
        let personal = user.get(&key);
        match (
            item.as_table_mut(),
            personal.and_then(Item::as_table),
            personal,
        ) {
            (Some(child), Some(table), _) => merge(child, table, &path, hashes),
            (Some(child), None, None) => merge(child, &Table::new(), &path, hashes),
            (_, _, Some(value)) => *item = value.clone(),
            (None, _, None) => hashes.push(digest(&path, item)),
        }
    }
    for (key, value) in user {
        if !defaults.contains_key(key) {
            defaults.insert(key, value.clone());
        }
    }
}

pub(super) fn mixed(name: &str, body: &str, user: &str) -> io::Result<String> {
    let mut defaults = body.parse::<DocumentMut>().map_err(io::Error::other)?;
    let user = user.parse::<DocumentMut>().map_err(io::Error::other)?;
    let mut hashes = Vec::new();
    merge(&mut defaults, &user, "", &mut hashes);
    Ok(mark(
        name,
        defaults.to_string().trim_end(),
        &hashes.join(" "),
    ))
}
