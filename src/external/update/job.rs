use super::{apply, notify};
use crate::external::doctor::batch;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::{
    env,
    fs::File,
    io::{self, Read, Seek, Write},
    os::unix::process::CommandExt,
    process::{Child, Command},
};

#[derive(Serialize, Deserialize)]
pub(crate) struct Request {
    pub tag: String,
    pub identity: String,
    pub tools: Option<Vec<Vec<String>>>,
}

pub(crate) struct Job {
    child: Child,
    log: File,
}

impl Job {
    pub(crate) fn start(request: &Request) -> io::Result<Self> {
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&mut input, request)?;
        input.rewind()?;
        let reader = tempfile::NamedTempFile::new()?;
        let log = reader.reopen()?;
        let child = Command::new(env::current_exe()?)
            .args(["update", "run-popup"])
            .process_group(0)
            .stdin(input)
            .stderr(log.try_clone()?)
            .stdout(log)
            .spawn()?;
        Ok(Self {
            child,
            log: reader.into_file(),
        })
    }

    pub(crate) fn poll(&mut self) -> io::Result<(String, bool)> {
        let done = self.child.try_wait()?;
        self.log.rewind()?;
        let mut text = String::new();
        (&mut self.log).take(65536).read_to_string(&mut text)?;
        if done.is_none() && text.contains("Updating tools...") {
            let tail = batch::log();
            let mut lines = tail.lines().rev().take(8).collect::<Vec<_>>();
            lines.reverse();
            text.push_str(&lines.join("\n"));
        }
        if let Some(status) = done
            && !status.success()
        {
            let _ = write!(text, "Update failed ({status}). Close and reopen to retry.");
        }
        Ok((super::progress::display(&text), done.is_some()))
    }

    #[cfg(test)]
    pub(crate) fn spawn_test(child: Child, log: File) -> Self {
        Self { child, log }
    }
}

pub(crate) fn run() -> io::Result<()> {
    let request: Request = serde_json::from_reader(io::stdin().take(65536))?;
    let Some((release, binary)) = apply(Some((&request.tag, &request.identity)), |s| {
        let _ = writeln!(io::stdout(), "{s}");
    })?
    else {
        return Ok(());
    };
    if let Some(commands) = request.tools {
        if let Err(e) = super::state::applied(&release.tag_name) {
            let _ = writeln!(io::stdout(), "Reminder: {e}");
        }
        if let Err(e) = notify::completed(&release) {
            let _ = writeln!(io::stdout(), "Coordinator notice: {e}");
        }
        tools(&commands, &binary);
    }
    let _ = writeln!(
        io::stdout(),
        "Updated. Close and reopen this popup to use the new version."
    );
    Ok(())
}

fn tools(commands: &[Vec<String>], binary: &std::path::Path) {
    if commands.is_empty() {
        return;
    }
    let _ = writeln!(io::stdout(), "Updating tools...");
    let commands = commands.iter().map(Vec::as_slice).collect::<Vec<_>>();
    match batch::start_with(&commands, binary) {
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
            let _ = writeln!(io::stdout(), "Another tool update batch is running.");
        }
        result => {
            if !result
                .and_then(|mut child| child.wait())
                .is_ok_and(|status| status.success())
            {
                let _ = writeln!(
                    io::stdout(),
                    "Tool updates failed. See the Doctor update log."
                );
            }
        }
    }
}
