use super::super::{Error, Path, fs};
use rustix::process::{Pid, test_kill_process};

pub(in crate::external::setup) fn lock(path: &Path) -> Result<Option<u32>, Error> {
    if !path.is_symlink() {
        if path.try_exists()? {
            return Err(Error::Refused(format!("cannot take {}", path.display())));
        }
        return Ok(None);
    }
    let target = fs::read_link(path)?;
    if !target
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .all(u8::is_ascii_digit)
    {
        return Err(Error::Refused(format!(
            "unknown install lock at {}",
            path.display()
        )));
    }
    let Some(pid) = target
        .to_string_lossy()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 0)
    else {
        return Ok(None);
    };
    let Some(owner) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return Ok(None);
    };
    match test_kill_process(owner) {
        Ok(()) => Ok(Some(pid)),
        Err(rustix::io::Errno::SRCH) => Ok(None),
        Err(error) => Err(Error::Read(path.into(), error.into())),
    }
}
