use super::{Files, Row, Session};
impl Session {
    pub(super) fn keys(&mut self, files: &Files, rows: &[Row], input: &str) {
        if input.is_empty() && self.escape == "\x1b" {
            self.escape.clear();
            self.key(files, rows, '\x1b');
        }
        for c in input.chars() {
            if self.escape == "\x1b" && c != '[' {
                self.escape.clear();
                self.key(files, rows, '\x1b');
            }
            if c == '\x1b' || !self.escape.is_empty() {
                self.sequence(c, files, rows);
                continue;
            }
            self.key(files, rows, c);
        }
    }

    fn sequence(&mut self, c: char, files: &Files, rows: &[Row]) {
        self.escape.push(c);
        if self.escape.len() > 32 {
            self.escape.clear();
            return;
        }
        if self.escape.len() < 3 || !('@'..='~').contains(&c) {
            return;
        }
        let seq = std::mem::take(&mut self.escape);
        if self.editor.is_some() {
            return;
        }
        match seq.as_str() {
            "\x1b[5~" => self.page.index = self.page.index.saturating_sub(1),
            "\x1b[6~" => self.page.index += 1,
            _ => self.mouse(files, rows, &seq),
        }
    }

    fn mouse(&mut self, files: &Files, rows: &[Row], seq: &str) {
        let Some(body) = seq.strip_prefix("\x1b[<").and_then(|s| s.strip_suffix('M')) else {
            return;
        };
        let mut parts = body.split(';');
        let button = parts.next();
        let line = parts
            .nth(1)
            .and_then(|s| s.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1));
        match button {
            Some("64") => self.page.index = self.page.index.saturating_sub(1),
            Some("65") => self.page.index += 1,
            Some("0") => {
                if let Some(&i) = line.and_then(|n| self.page.hits.get(n)) {
                    self.jump(files, &rows[i], i);
                }
            }
            _ => {}
        }
    }
}
