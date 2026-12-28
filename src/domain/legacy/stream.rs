use super::{BTreeSet, Selection};
use std::io::{self, BufRead, Read};

impl<'a> Selection<'a> {
    pub(crate) fn kinds(&self, mut data: impl BufRead) -> io::Result<BTreeSet<&'a str>> {
        const CHUNK: u64 = 1024 * 1024;
        let mut kinds = BTreeSet::new();
        let mut buf = vec![];
        let mut start = true;
        if data.fill_buf()?.is_empty() {
            kinds.extend(self.classify(""));
        }
        loop {
            let n = data.by_ref().take(CHUNK).read_until(b'\n', &mut buf)?;
            if n == 0 {
                break;
            }
            let text = match str::from_utf8(&buf) {
                Ok(s) => s,
                Err(e) if e.error_len().is_none() => {
                    str::from_utf8(&buf[..e.valid_up_to()]).map_err(io::Error::other)?
                }
                Err(_) => return binary(data),
            };
            if text.contains('\0') {
                return binary(data);
            }
            if start {
                kinds.extend(self.classify(text.strip_suffix('\n').unwrap_or(text)));
            }
            start = text.ends_with('\n');
            buf.drain(..text.len());
        }
        if !buf.is_empty() {
            kinds.clear();
        }
        Ok(kinds)
    }
}

fn binary<'a>(mut data: impl Read) -> io::Result<BTreeSet<&'a str>> {
    io::copy(&mut data, &mut io::sink())?;
    Ok(BTreeSet::new())
}
