use super::{Error, Result};
use std::slice::Iter;

#[derive(Default)]
pub(crate) struct Target<'a> {
    command: Option<&'a str>,
    pub(crate) selector: Option<&'a str>,
    repo: Option<&'a str>,
    flags: Vec<&'a str>,
    head: Option<&'a str>,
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
                self.value(name, value);
                return Ok(());
            }
            _ => (),
        }
        self.flags.push(word);
        Ok(())
    }
    fn value(&mut self, name: &'a str, value: &'a str) {
        match name {
            "-R" | "--repo" => self.repo = Some(value),
            "--match-head-commit" => self.head = Some(value),
            _ => self.flags.extend([name, value]),
        }
    }
    pub(crate) fn query(&self) -> Vec<String> {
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

        args
    }
    pub(super) fn pinned(&self, verified: Verified) -> Result<Vec<String>> {
        let command = self
            .command
            .ok_or_else(|| Error::Message("missing PR command".into()))?;
        let mut args = vec!["pr".to_owned(), command.to_owned()];
        args.extend(self.flags.iter().map(|s| (*s).to_owned()));
        if command == "merge" {
            if self.head.is_some_and(|head| head != verified.head) {
                return Err(Error::Message(format!(
                    "the requested merge head differs from the verified head {}",
                    verified.head
                )));
            }
            args.extend(["--match-head-commit".into(), verified.head]);
        }
        args.extend(["--".into(), verified.url]);
        Ok(args)
    }
}
pub(crate) struct Verified {
    pub url: String,
    pub head: String,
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_verified_merge() {
        let args = "pr -Racme/app merge 12 --squash -btext --match-head-commit abc"
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let target = Target::parse(&args).unwrap().unwrap();
        assert_eq!(&target.query()[4..], ["--repo", "acme/app", "--", "12"]);
        let verified = |head: &str| Verified {
            url: "verified".into(),
            head: head.into(),
        };
        assert!(target.pinned(verified("other")).is_err());
        assert_eq!(
            target.pinned(verified("abc")).unwrap(),
            [
                "pr",
                "merge",
                "--squash",
                "-b",
                "text",
                "--match-head-commit",
                "abc",
                "--",
                "verified"
            ]
        );
    }
}
