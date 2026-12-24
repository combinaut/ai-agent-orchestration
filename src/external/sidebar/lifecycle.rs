use super::{Duration, Session, env, fs, io, json};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    io::Read,
    os::unix::{fs::FileExt, process::CommandExt},
    process::{Child, Command, Stdio},
};
fn generation() -> io::Result<String> {
    let mut bytes = [0; 16];
    #[cfg(target_os = "linux")]
    if rustix::rand::getrandom(&mut bytes[..], rustix::rand::GetRandomFlags::empty())?
        != bytes.len()
    {
        return Err(io::Error::other("incomplete renderer generation"));
    }
    #[cfg(not(target_os = "linux"))]
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}
fn ready(child: &mut Child) -> io::Result<bool> {
    let pipe = child
        .stdout
        .as_mut()
        .ok_or_else(|| io::Error::other("missing readiness pipe"))?;
    let mut fds = [PollFd::new(&*pipe, PollFlags::IN)];
    let timeout = Timespec {
        tv_sec: 5,
        tv_nsec: 0,
    };
    if poll(&mut fds, Some(&timeout))? == 0 {
        return Ok(false);
    }
    let mut byte = [0];
    Ok(pipe.read(&mut byte)? == 1 && byte == *b"1")
}
fn launch(id: &str) -> io::Result<Child> {
    let mut child = Command::new(env::current_exe()?)
        .args(["sidebar", "render"])
        .env("ORCH_RENDER_GENERATION", id)
        .process_group(0)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    if matches!(ready(&mut child), Ok(true)) {
        return Ok(child);
    }
    let _ = child.kill();
    child.wait()?;
    Err(io::Error::other(
        "Sidebar renderer did not complete its first frame",
    ))
}
impl Session {
    pub(crate) fn render(&self) -> io::Result<()> {
        let id = env::var("ORCH_RENDER_GENERATION").map_err(io::Error::other)?;
        let _lease = self
            .lock("renderer", Duration::ZERO)?
            .ok_or_else(|| io::Error::other("Renderer busy"))?;
        self.frames(&id)
    }
    fn enabled(&self) -> io::Result<bool> {
        let data = self.call("plugin.list", &json!({}))?;
        Ok(data["plugins"].as_array().is_some_and(|list| {
            list.iter()
                .any(|p| p["plugin_id"] == "combinaut.agents" && p["enabled"] == true)
        }))
    }
    fn claim(&self, id: &str) -> io::Result<fs::File> {
        let path = self.path.with_extension("renderer");
        let file = fs::OpenOptions::new().write(true).open(path)?;
        if file.metadata()?.len() > 0 {
            file.write_all_at(id.as_bytes(), 0)?;
        }
        self.lock("renderer", Duration::from_secs(8))?
            .ok_or_else(|| io::Error::other("Sidebar renderer did not release its lock"))
    }
    pub(crate) fn start(&self, recovery: bool) -> io::Result<()> {
        let starter = self
            .lock("start", Duration::ZERO)?
            .ok_or_else(|| io::Error::other("Sidebar startup already in progress"))?;
        let existing = self.lock("renderer", Duration::ZERO)?;
        if recovery && (existing.is_none() || !self.enabled()?) {
            return Ok(());
        }
        self.configure()?;
        let id = generation()?;
        let lease = match existing {
            Some(file) => file,
            None => self.claim(&id)?,
        };
        lease.write_all_at(id.as_bytes(), 0)?;
        lease.set_len(32)?;
        drop(lease);
        let mut child = launch(&id)?;
        super::clear_pending(&self.pending)?;
        drop(starter);
        if recovery {
            child.wait()?;
        }
        Ok(())
    }
}

#[test]
fn distinct_generation_ids() {
    let id = generation().unwrap();
    assert_eq!(id.len(), 32);
    assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(id, generation().unwrap());
}

#[test]
fn first_frame_is_acknowledged_after_renderer_exit() {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "printf 1"])
        .env_clear()
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert!(ready(&mut child).unwrap());
}
