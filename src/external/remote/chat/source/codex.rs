use super::{Dir, File, Path, directory, regular, root};
use std::io::{BufRead, BufReader, Read};

pub(super) fn locate(base: &Path, sid: &str) -> Option<File> {
    let sessions = directory(&root(base)?, "sessions")?;
    let suffix = format!("-{sid}.jsonl");
    let mut scan = Scan {
        left: 4096,
        suffix: &suffix,
        file: None,
    };
    scan.visit(&sessions, 0)?;
    let mut file = scan.file?;
    let mut line = Vec::new();
    BufReader::new((&mut file).take(65536))
        .read_until(b'\n', &mut line)
        .ok()?;
    let head: serde_json::Value = serde_json::from_slice(&line).ok()?;
    (head["type"] == "session_meta" && head["payload"]["id"] == sid).then_some(file)
}

struct Scan<'a> {
    left: usize,
    suffix: &'a str,
    file: Option<File>,
}

impl Scan<'_> {
    fn visit(&mut self, dir: &File, depth: u8) -> Option<()> {
        for entry in Dir::read_from(dir).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().to_str().ok()?;
            if name.starts_with('.') {
                continue;
            }
            self.left = self.left.checked_sub(1)?;
            self.entry(dir, depth, name)?;
        }
        Some(())
    }

    fn entry(&mut self, dir: &File, depth: u8, name: &str) -> Option<()> {
        if name.starts_with("rollout-") && name.ends_with(self.suffix) {
            if self.file.is_some() {
                return None;
            }
            self.file = Some(regular(dir, name)?);
        } else if depth < 3 && name.bytes().all(|b| b.is_ascii_digit()) {
            self.visit(&directory(dir, name)?, depth + 1)?;
        }
        Some(())
    }
}
