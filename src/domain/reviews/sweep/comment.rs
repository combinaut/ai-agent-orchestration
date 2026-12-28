use crate::domain::reviews::gate::{evidence::MARKER, field, post::TRAILER};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::ZlibEncoder};
use serde_json::Value;
use std::fmt::Write as _;
use std::io::Write;
fn cell(text: &str) -> String {
    text.lines()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('\\', "&#92;")
        .replace('|', "\\|")
}
fn code(text: &str) -> String {
    let literal = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' {
                c.to_string()
            } else {
                format!("&#{};", u32::from(c))
            }
        })
        .collect::<String>();
    format!("<code>{literal}</code>")
}
fn row(item: &Value) -> String {
    let f = |key| field(item, key);
    let mut path = f("file").to_owned();
    if item["line"] != 0 {
        let _ = write!(path, ":{}", item["line"]);
    }
    let class = if item["dispute"].is_string() {
        format!("disputed {}", code(f("dispute")))
    } else {
        f("class").into()
    };
    format!(
        "| {} | {class} | {} | {} | {} | {} | {} |",
        f("id"),
        code(&path),
        cell(f("category")),
        f("verdict"),
        cell(f("summary")),
        cell(f("reason"))
    )
}
fn table(data: &Value, fold: bool) -> String {
    let Some(items) = data.as_array().filter(|a| !a.is_empty()) else {
        return String::new();
    };
    let title = if fold {
        format!("<details><summary>Dropped ({})</summary>", items.len())
    } else {
        "**Kept**".into()
    };
    let rows = items.iter().map(row).collect::<Vec<_>>().join("\n");
    let end = if fold { "</details>\n\n" } else { "" };
    format!(
        "{title}\n\n| id | class | where | category | verdict | finding | reason |\n|---|---|---|---|---|---|---|\n{rows}\n\n{end}"
    )
}
fn pack(text: &str) -> Result<String, String> {
    if text.len() > 4 * 1024 * 1024 {
        return Err(format!(
            "the sweep record needs {} bytes; a compressed record may hold 4194304; the record is kept locally",
            text.len()
        ));
    }
    let mut z = ZlibEncoder::new(vec![], Compression::best());
    z.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(format!(
        "<!-- orch-sweep-record-z\n{}\n-->",
        STANDARD.encode(z.finish().map_err(|e| e.to_string())?)
    ))
}
fn summary(r: &Value) -> String {
    let count = r["items"].as_array().map_or(0, Vec::len);
    let mut line = format!(
        "Raw findings {}, kept {count}, open fix {}.",
        r["findings"], r["open_fix"]
    );
    let counts = super::jobs::VERDICTS
        .iter()
        .filter(|k| r["verdicts"][**k] != 0)
        .map(|k| format!("{k} {}", r["verdicts"][*k]))
        .collect::<Vec<_>>();
    if !counts.is_empty() {
        let _ = write!(line, " Verdicts: {}.", counts.join(", "));
    }
    line
}
pub(crate) fn body(r: &Value, trailer: bool) -> Result<String, String> {
    let (header, sign) = heading(r);
    let kept = table(&r["items"], false);
    let dropped = table(&r["dropped"], true);
    let line = summary(r);
    let text = r.to_string();
    let mut size = 0;
    for (limit, compressed) in [(2, false), (2, true), (1, true), (0, true)] {
        let block = if compressed {
            pack(&text)?
        } else {
            format!(
                "<!-- orch-sweep-record\n{}\n-->",
                text.replace("--", "\\u002d\\u002d")
            )
        };
        let tables = visible(limit, r["findings"] == 0, &kept, &dropped);
        let body = if trailer {
            format!("{header}{tables}{line}\n\n{block}\n\n{sign}\n")
        } else {
            format!("{header}{tables}{line}\n\n{block}\n")
        };
        size = body.chars().count();
        if size <= 65_536 {
            return Ok(body);
        }
    }
    Err(format!(
        "the sweep comment needs {size} characters; GitHub allows 65536; the record is kept locally"
    ))
}

fn heading(r: &Value) -> (String, &'static str) {
    let runtime = field(r, "runtime");
    let trailer = if runtime == "codex" {
        TRAILER
    } else {
        "*(Generated using Claude Code)*"
    };
    let header = format!(
        "{MARKER}\n### Finalize sweep at \x60{}\x60\n\nFull sweep of the PR diff, merge base \x60{}\x60. Runtime {runtime}, model {}: {} slices, {} sweep agents, {} validators.\n\n",
        field(r, "head"),
        field(r, "base"),
        field(r, "model"),
        r["slices"],
        r["sweep_agents"],
        r["validators"]
    );
    (header, trailer)
}

fn visible(limit: u8, empty: bool, kept: &str, dropped: &str) -> String {
    if empty {
        return "No findings.\n\n".into();
    }
    if limit == 2 {
        return format!("{kept}{dropped}");
    }
    let (shown, omitted) = if limit == 1 {
        (kept, "Dropped")
    } else {
        ("", "Kept, Dropped")
    };
    format!(
        "{shown}Tables left out to fit GitHub's comment limit: {omitted}; the record below holds every finding.\n\n"
    )
}

#[test]
fn compressed_block_accepts_up_to_four_mib() {
    let mut text = "x".repeat(4 * 1024 * 1024);
    assert!(pack(&text).is_ok());
    text.push('x');
    assert!(pack(&text).is_err());
}
