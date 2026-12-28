use super::{Error, Exec, Herdr, Result, read};
use crate::domain::agents::start::valid_pane;
use std::{fs::File, io::Write, os::unix::fs::FileTypeExt, path::Path};

pub(crate) fn set(client: &impl Herdr, pane: &str, title: &str) -> Result<()> {
    if !valid_pane(pane) || title.is_empty() || title.contains(char::is_control) {
        return Err(Error::Usage("invalid pane or title"));
    }
    let data = client.query(&["pane", "process-info", "--pane", pane])?;
    let pid = data["process_info"]["shell_pid"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(Error::Invalid("missing shell pid"))?;
    let bytes = read(
        Exec::cmd("ps").args(["-p", &pid.to_string(), "-o", "tty="]),
        None,
    )?;
    let tty = String::from_utf8_lossy(&bytes);
    let tty = tty.trim().trim_start_matches("/dev/");
    let path = Path::new("/dev").join(tty);
    if !(tty.starts_with("tty") || tty.starts_with("pts/"))
        || tty.contains("..")
        || !path.metadata()?.file_type().is_char_device()
    {
        return Err(Error::Invalid("pane has no local terminal"));
    }
    write!(
        File::options().write(true).open(path)?,
        "\x1b]0;{title}\x07"
    )?;
    Ok(())
}
