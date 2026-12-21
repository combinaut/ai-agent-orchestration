use super::{
    Config,
    herdr::{Herdr, ROOT},
};
use crate::domain::todo::{
    Error,
    question::{Action, Panes, Request},
};
use std::{
    env, fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn execute(config: &Config, args: &[String]) -> Result<(), Error> {
    let dir = std::path::absolute(config.path("ORCH_USER_QUESTIONS_DIR", "questions"))?;
    let herdr = Herdr::new(config);
    if args.len() == 2 && env::var_os("ORCH_QUESTION_LOCKED").is_none_or(|s| s.is_empty()) {
        return Err(Command::new(&herdr.python)
            .arg(Path::new(ROOT).join("watchers/question_lock.py"))
            .arg("--run")
            .arg(env::current_exe()?)
            .arg("ask-user-question")
            .args(args)
            .env("ORCH_QUESTION_LOCKED", "1")
            .env("ORCH_USER_QUESTIONS_DIR", &dir)
            .exec()
            .into());
    }
    let request = Request::parse(args, args.get(1).is_some_and(|s| Path::new(s).is_file()))?;
    let question = Question {
        dir: &dir,
        request: &request,
        herdr: &herdr,
        title: format!("Q: {}", request.slug),
    };
    question.act()
}

struct Question<'a> {
    dir: &'a Path,
    request: &'a Request,
    herdr: &'a Herdr,
    title: String,
}

impl Question<'_> {
    fn file(&self, suffix: &str) -> PathBuf {
        self.dir.join(format!("{}.{suffix}", self.request.slug))
    }

    fn act(&self) -> Result<(), Error> {
        if let Action::Open(file) = &self.request.action
            && !file.is_file()
        {
            return Err(Error::Missing(file.clone()));
        }
        let list = self.herdr.query(&["list"])?;
        let panes = Panes::parse(&list);
        let existing = panes.named(&self.title);
        match &self.request.action {
            Action::Open(file) => self.open(file, existing, &panes),
            Action::Close | Action::Hide => self.close(existing),
        }
    }

    fn close(&self, existing: Option<&str>) -> Result<(), Error> {
        let mut cmd = Command::new(&self.herdr.python);
        cmd.arg(Path::new(ROOT).join("watchers/question_lock.py"))
            .arg("--hide")
            .arg(Path::new(ROOT).join("watchers/close-pane.sh"))
            .arg(existing.unwrap_or_default())
            .env("ORCH_USER_QUESTIONS_DIR", self.dir);
        if !cmd.status()?.success() {
            return Err(Error::Child);
        }
        if matches!(self.request.action, Action::Hide) {
            return Ok(());
        }
        for entry in fs::read_dir(self.dir)? {
            let path = entry?.path();
            if path
                .file_name()
                .is_some_and(|n| self.request.owns(&n.to_string_lossy()))
            {
                remove(&path)?;
            }
        }
        Ok(())
    }

    fn open(&self, file: &Path, existing: Option<&str>, panes: &Panes<'_>) -> Result<(), Error> {
        let marker = self.file("opening");
        if let Some(id) = existing {
            remove(&marker)?;
            return Err(Error::Duplicate(id.into()));
        }
        let canonical = self.file("md");
        if std::path::absolute(file)? != canonical {
            return Err(Error::Canonical(canonical));
        }
        Self::recover(&marker, panes)?;
        let list = self.herdr.query(&["list"])?;
        let fresh = Panes::parse(&list);
        let anchor = self.anchor(&fresh)?;
        let split = self
            .herdr
            .query(&["split", anchor, "--direction", "down", "--no-focus"])?;
        let id = split["result"]["pane"]["pane_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or(Error::Child)?;
        fs::write(&marker, format!("{id}\n"))?;
        let result = self.herdr.finish(id, &self.title, &canonical);
        if result.is_err() {
            Herdr::close(id)?;
        }
        remove(&marker)?;
        result
    }

    fn recover(marker: &Path, panes: &Panes<'_>) -> Result<(), Error> {
        if !marker.exists() {
            return Ok(());
        }
        let recorded = fs::read_to_string(marker)?;
        if let Some(id) = recorded
            .split_whitespace()
            .next()
            .and_then(|id| panes.live(id))
        {
            Herdr::close(id).map_err(|_| Error::Close(id.into()))?;
        }
        remove(marker)
    }

    fn anchor<'a>(&self, panes: &Panes<'a>) -> Result<&'a str, Error> {
        let caller = env::var("HERDR_PANE_ID").unwrap_or_default();
        let path = self.file("asker-pane");
        if let Some(id) = panes.live(&caller) {
            fs::write(path, format!("{id}\n"))?;
            return Ok(id);
        }
        remove(&path)?;
        panes.fallback()
    }
}

fn remove(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
