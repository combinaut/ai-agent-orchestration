use super::{Error, Gh, Reply, Request, Result, Time};
use std::slice::Iter;

#[derive(Default)]
pub(super) struct Target<'a> {
    command: Option<&'a str>,
    selector: Option<&'a str>,
    repo: Option<&'a str>,
    undo: bool,
    disable: bool,
}
impl<'a> Target<'a> {
    pub(super) fn parse(args: &'a [String]) -> Result<Option<Self>> {
        let Some((first, rest)) = args.split_first() else {
            return Ok(None);
        };
        if first != "pr" {
            return Ok(None);
        }
        let mut target = Self::default();
        let mut flags = true;
        let mut words = rest.iter();
        while let Some(word) = words.next() {
            if flags && word == "--" {
                flags = false;
                continue;
            }
            if flags && word.starts_with('-') {
                target.flag(word, &mut words)?;
                continue;
            }
            if !target.position(word)? {
                return Ok(None);
            }
        }
        match target.command {
            Some("ready") if !target.undo => Ok(Some(target)),
            Some("merge") if !target.disable => Ok(Some(target)),
            _ => Ok(None),
        }
    }
    fn position(&mut self, word: &'a str) -> Result<bool> {
        if self.command.is_none() {
            self.command = Some(word);
            return Ok(matches!(word, "ready" | "merge"));
        }
        if self.selector.replace(word).is_some() {
            return Err(Error::Message(
                "expected a single pull request selector".into(),
            ));
        }
        Ok(true)
    }
    fn flag(&mut self, word: &'a str, words: &mut Iter<'a, String>) -> Result<()> {
        let (name, value) = split(word);
        let enabled = value.is_none_or(|s| matches!(s, "1" | "t" | "T" | "true" | "True" | "TRUE"));
        match name {
            "--undo" => self.undo = enabled,
            "--disable-auto" => self.disable = enabled,
            "-R"
            | "--repo"
            | "-A"
            | "--author-email"
            | "-b"
            | "--body"
            | "-F"
            | "--body-file"
            | "-t"
            | "--subject"
            | "--match-head-commit" => {
                let value = value
                    .or_else(|| words.next().map(String::as_str))
                    .ok_or_else(|| Error::Message(format!("flag needs an argument: {name}")))?;
                if matches!(name, "-R" | "--repo") {
                    self.repo = Some(value);
                }
            }
            _ => (),
        }
        Ok(())
    }
    pub(super) fn verify(&self, client: &impl Gh, deadline: Time) -> Result<Reply> {
        let mut args = vec![
            "pr".into(),
            "view".into(),
            "--json".into(),
            "url,headRefOid,baseRefOid,baseRefName,author,reviews,comments".into(),
        ];
        if let Some(repo) = self.repo {
            args.extend(["--repo".into(), repo.into()]);
        }
        if let Some(selector) = self.selector {
            args.extend(["--".into(), selector.into()]);
        }
        let result = client.invoke(&Request {
            args: &args,
            caller: "github_write.py",
            deadline,
            base: 60.,
            jitter: 1.,
            input: None,
        });
        let reason = match result {
            Err(e) => format!("cannot read pull request: {e}"),
            Ok(reply) if reply.code != 0 => reply
                .stderr
                .lines()
                .last()
                .unwrap_or("gh pr view failed")
                .into(),
            Ok(_) => "acceptance gate unavailable".into(),
        };
        let lines = ["independent review", "finalize sweep", "pr-defend"]
            .map(|s| format!("FAIL {s} - {reason}"));
        Err(Error::Message(lines.join("\n")))
    }
}
fn split(word: &str) -> (&str, Option<&str>) {
    if let Some((name, value)) = word.split_once('=') {
        return (name, Some(value));
    }
    if word.len() > 2 && matches!(word.get(..2), Some("-R" | "-A" | "-b" | "-F" | "-t")) {
        return (&word[..2], Some(&word[2..]));
    }
    (word, None)
}
