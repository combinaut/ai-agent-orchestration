use super::{Paths, Release};
use crate::external::{doctor, popup};
use serde_json::json;
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::Path,
    time::Duration,
};

pub(super) fn completed(release: &Release) -> io::Result<()> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    let dir = paths.claude.root().join("coordinator");
    let count = release.changes().count();
    let noun = if count == 1 { "change" } else { "changes" };
    let stamp = jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%d %H:%M")
        .to_string();
    let line = format!(
        "- {stamp}: orch updated to {}: {count} {noun}",
        release.tag_name
    );
    append(&dir, &line)?;
    let binding = dir.join("watchers/bindings/coordinator.json");
    let Some(v) = doctor::binding(paths.claude.home(), &binding) else {
        return Err(io::Error::other("No live Coordinator binding"));
    };
    let path = Path::new(v["socket"].as_str().unwrap_or_default());
    let info = path.symlink_metadata()?;
    if !info.file_type().is_socket() || info.uid() != rustix::process::getuid().as_raw() {
        return Err(io::Error::other("Invalid Coordinator socket"));
    }
    let mut stream = UnixStream::connect(path)?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    writeln!(stream, "{}", json!({"type":"auth","token":v["token"]}))?;
    writeln!(
        stream,
        "{}",
        json!({"type":"user","message":{"role":"user","content":line}})
    )
}

fn append(dir: &Path, line: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let _lock = popup::lock(&dir.join("notes.lock"))?;
    let mut file = fs::File::options()
        .read(true)
        .append(true)
        .create(true)
        .open(dir.join("notes.md"))?;
    if file.metadata()?.len() > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != [b'\n'] {
            writeln!(file)?;
        }
    }
    writeln!(file, "{line}")?;
    file.sync_all()
}
