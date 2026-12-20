use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::ffi::OsStr;
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::domain::slots::{
    Entry, LOCK_MAX_AGE, Note, PidField, ProcessId, Processes, Record, SlotError, SlotFile,
    SlotName, lock_is_abandoned,
};

const EVENTS_MAX_BYTES: u64 = 64 * 1024;

/// The folder that holds one file per slot, shared with the old heavy-slot.
pub(crate) struct SlotFolder {
    dir: PathBuf,
    own_id: ProcessId,
}

/// The `.lock` folder, held by this process.
pub(crate) struct FolderLock {
    path: PathBuf,
    owner: LockOwner,
    directory: File,
    _exclusive: File,
}

#[derive(PartialEq, Eq)]
struct LockOwner {
    pid: PidField,
    started: String,
}

enum NewFolder {
    Created,
    Exists,
    NotAFolder,
}

impl LockOwner {
    fn stage(&self, draft: &Path) -> std::io::Result<File> {
        fs::create_dir(draft)?;
        fs::write(draft.join("pid"), format!("{}\n", self.pid))?;
        fs::write(draft.join("started"), format!("{}\n", self.started))?;
        File::open(draft)
    }

    fn read(lock: &Path) -> Self {
        let word = |name| {
            let text = fs::read_to_string(lock.join(name)).unwrap_or_default();
            text.trim_end().to_owned()
        };
        Self {
            pid: word("pid").as_str().into(),
            started: word("started"),
        }
    }
}

fn same_file(file: &File, path: &Path) -> bool {
    file.metadata()
        .and_then(|original| {
            fs::symlink_metadata(path)
                .map(|now| original.dev() == now.dev() && original.ino() == now.ino())
        })
        .unwrap_or(false)
}

impl FolderLock {
    pub(crate) fn held(&self) -> bool {
        same_file(&self.directory, &self.path) && LockOwner::read(&self.path) == self.owner
    }
}

impl Drop for FolderLock {
    fn drop(&mut self) {
        if self.held() {
            let _ = clear(&self.path, &self.directory, &self.owner);
        }
    }
}

fn clear(lock: &Path, directory: &File, owner: &LockOwner) -> Result<bool, Errno> {
    let displaced = lock.with_file_name(format!(".lock.stale.{}", std::process::id()));
    renameat_with(CWD, lock, CWD, &displaced, RenameFlags::NOREPLACE)?;
    if !same_file(directory, &displaced) || LockOwner::read(&displaced) != *owner {
        let _ = renameat_with(CWD, &displaced, CWD, lock, RenameFlags::NOREPLACE);
        return Ok(false);
    }
    remove_lock(&displaced);
    Ok(true)
}

fn remove_lock(path: &Path) {
    for name in ["pid", "started"] {
        let _ = fs::remove_file(path.join(name));
    }
    let _ = fs::remove_dir(path);
}

fn unsupported(error: Errno) -> bool {
    [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::INVAL].contains(&error)
}

fn age(path: &Path, now: SystemTime) -> Option<Duration> {
    let modified = fs::metadata(path).and_then(|it| it.modified()).ok()?;
    Some(now.duration_since(modified).unwrap_or_default())
}

pub(crate) enum LockAttempt {
    Acquired(FolderLock),
    Busy,
    NotAFolder(PathBuf),
}

/// Who holds a slot name.
#[derive(Debug)]
pub(crate) enum Occupant {
    Nobody,
    Slot(Entry),
    DanglingLink,
    Unknown,
}

/// The start time `take` saved for a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedStart {
    pub(crate) pid: PidField,
    pub(crate) start: String,
}

impl std::str::FromStr for SavedStart {
    type Err = ();
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut words = text.split_whitespace();
        Ok(Self {
            pid: words.next().ok_or(())?.into(),
            start: words.next().ok_or(())?.to_owned(),
        })
    }
}

impl Occupant {
    pub(crate) fn record(&self) -> Option<&Record> {
        match self {
            Self::Slot(Entry::Readable { record, .. }) => Some(record),
            _ => None,
        }
    }

    pub(crate) fn pid(&self) -> Option<ProcessId> {
        self.record()?.pid
    }
}

fn read_regular(path: &Path, limit: u64, flags: OFlags) -> std::io::Result<(Vec<u8>, SystemTime)> {
    let invalid = ErrorKind::InvalidData;
    if !path.metadata()?.is_file() {
        return Err(invalid.into());
    }
    let file = File::from(rustix::fs::open(
        path,
        flags | OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )?);
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(invalid.into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid.into());
    }
    Ok((bytes, meta.modified()?))
}

fn unreadable_modified(path: &Path, error: ErrorKind) -> Option<SystemTime> {
    if matches!(error, ErrorKind::NotFound | ErrorKind::InvalidData) {
        return None;
    }
    path.metadata()
        .ok()
        .filter(fs::Metadata::is_file)?
        .modified()
        .ok()
}

fn read_sidecar(path: &Path) -> Option<String> {
    let (bytes, _) = read_regular(path, 256, OFlags::NOFOLLOW).ok()?;
    String::from_utf8(bytes).ok()
}

fn publish_pid(
    lock: &FolderLock,
    pid: ProcessId,
    draft: &Path,
    slot: &Path,
) -> std::io::Result<Option<File>> {
    let mut file = File::create_new(draft)?;
    writeln!(file, "{pid}")?;
    if !lock.held() {
        return Ok(None);
    }
    renameat_with(CWD, draft, CWD, slot, RenameFlags::NOREPLACE)?;
    Ok(Some(file))
}

fn save(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_file_name(format!(".pending.{}", std::process::id()));
    fs::write(&draft, text)?;
    fs::rename(draft, path)
}

impl SlotFolder {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            own_id: ProcessId::own(),
        }
    }

    fn cannot_write(&self) -> SlotError {
        SlotError::CannotWrite(self.dir.clone())
    }

    fn cannot_read(&self, error: &std::io::Error) -> SlotError {
        SlotError::CannotRead {
            path: self.dir.clone(),
            problem: error.to_string(),
        }
    }

    fn create(&self, path: &Path) -> Result<NewFolder, SlotError> {
        match fs::create_dir(path) {
            Ok(()) => Ok(NewFolder::Created),
            Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(self.cannot_write()),
            Err(_) if path.is_dir() || path.symlink_metadata().is_err() => Ok(NewFolder::Exists),
            Err(_) => Ok(NewFolder::NotAFolder),
        }
    }

    fn own_lock(
        &self,
        path: PathBuf,
        now: SystemTime,
        exclusive: File,
    ) -> Result<LockAttempt, SlotError> {
        let draft = self.dir.join(".lock.pending");
        remove_lock(&draft);
        let owner = LockOwner {
            pid: PidField::Valid(self.own_id),
            started: now
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
                .to_string(),
        };
        let directory = owner.stage(&draft).map_err(|_| self.cannot_write())?;
        if let Err(error) = renameat_with(CWD, &draft, CWD, &path, RenameFlags::NOREPLACE) {
            remove_lock(&draft);
            return self.rename_failure(error);
        }
        Ok(LockAttempt::Acquired(FolderLock {
            path,
            owner,
            directory,
            _exclusive: exclusive,
        }))
    }

    fn rename_failure(&self, error: rustix::io::Errno) -> Result<LockAttempt, SlotError> {
        if unsupported(error) {
            return Err(SlotError::UnsupportedRename(self.dir.clone()));
        }
        match error {
            Errno::EXIST | Errno::NOTEMPTY | Errno::NOENT => Ok(LockAttempt::Busy),
            _ => Err(self.cannot_write()),
        }
    }

    fn reclaim(
        lock: &Path,
        directory: &File,
        owner: &LockOwner,
        now: SystemTime,
        processes: &impl Processes,
    ) -> Result<bool, Errno> {
        if !same_file(directory, lock) || LockOwner::read(lock) != *owner {
            return Ok(false);
        }
        if !age(lock, now).is_some_and(|age| lock_is_abandoned(&owner.pid, age, processes)) {
            return Ok(false);
        }
        clear(lock, directory, owner)
    }

    fn entry(&self, name: &OsStr) -> Option<SlotFile> {
        let path = self.dir.join(name);
        let (entry, modified) = match read_regular(&path, 64 * 1024, OFlags::empty()) {
            Ok((bytes, time)) => {
                let record = Record::try_from(bytes.as_slice()).ok()?;
                (
                    Entry::Readable {
                        record,
                        is_link: path.is_symlink(),
                    },
                    time,
                )
            }
            Err(error) => (Entry::Unreadable, unreadable_modified(&path, error.kind())?),
        };
        Some(SlotFile {
            name: name.to_owned(),
            entry,
            modified,
        })
    }

    pub(crate) fn read_note(&self, name: &OsStr) -> Option<String> {
        let note = read_sidecar(&self.note(name))?;
        let text = note.trim_end();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn note(&self, name: &OsStr) -> PathBuf {
        self.dir.join(".notes").join(name)
    }

    fn start(&self, name: &OsStr) -> PathBuf {
        self.dir.join(".ids").join(name)
    }

    pub(crate) fn exists(&self) -> bool {
        self.dir.try_exists().unwrap_or(true)
    }

    pub(crate) fn try_lock(
        &self,
        now: SystemTime,
        processes: &impl Processes,
    ) -> Result<LockAttempt, SlotError> {
        let Some(exclusive) = self.exclusive()? else {
            return Ok(LockAttempt::Busy);
        };
        self.acquire(now, processes, exclusive)
    }

    fn exclusive(&self) -> Result<Option<File>, SlotError> {
        fs::create_dir_all(&self.dir).map_err(|_| self.cannot_write())?;
        let path = self.dir.join(".lock.rust");
        let flags =
            OFlags::RDONLY | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
        let exclusive = rustix::fs::open(path, flags, rustix::fs::Mode::from_raw_mode(0o666))
            .map(File::from)
            .map_err(|_| self.cannot_write())?;
        if !exclusive.metadata().is_ok_and(|m| m.is_file()) {
            return Err(self.cannot_write());
        }
        match exclusive.try_lock() {
            Ok(()) => Ok(Some(exclusive)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(_) => Err(self.cannot_write()),
        }
    }

    fn acquire(
        &self,
        now: SystemTime,
        processes: &impl Processes,
        exclusive: File,
    ) -> Result<LockAttempt, SlotError> {
        let lock = self.dir.join(".lock");
        match lock.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return self.own_lock(lock, now, exclusive);
            }
            Ok(m) if !m.is_dir() => return Ok(LockAttempt::NotAFolder(lock)),
            Err(_) => return Err(self.cannot_write()),
            Ok(_) => {}
        }
        let Ok(directory) = File::open(&lock) else {
            return Ok(LockAttempt::Busy);
        };
        let owner = LockOwner::read(&lock);
        let abandoned =
            age(&lock, now).is_some_and(|age| lock_is_abandoned(&owner.pid, age, processes));
        if !abandoned {
            return Ok(LockAttempt::Busy);
        }

        let reclaim = self.dir.join(".lock-reclaim");
        if age(&reclaim, now).is_some_and(|age| age > LOCK_MAX_AGE) {
            let _ = fs::remove_dir(&reclaim);
        }
        match self.create(&reclaim)? {
            NewFolder::Created => {}
            NewFolder::NotAFolder => return Ok(LockAttempt::NotAFolder(reclaim)),
            NewFolder::Exists => return Ok(LockAttempt::Busy),
        }
        let cleared = Self::reclaim(&lock, &directory, &owner, now, processes);
        let _ = fs::remove_dir(&reclaim);
        match cleared {
            Ok(true) => self.own_lock(lock, now, exclusive),
            Ok(false) => Ok(LockAttempt::Busy),
            Err(error) => self.rename_failure(error),
        }
    }

    pub(crate) fn entries(&self) -> Result<Vec<SlotFile>, SlotError> {
        let files = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            files => files.map_err(|error| self.cannot_read(&error))?,
        };
        let mut entries = files
            .filter_map(|file| self.visible_entry(file).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn visible_entry(
        &self,
        file: std::io::Result<fs::DirEntry>,
    ) -> Result<Option<SlotFile>, SlotError> {
        let name = file.map_err(|error| self.cannot_read(&error))?.file_name();
        if name.as_encoded_bytes().starts_with(b".") {
            return Ok(None);
        }
        Ok(self.entry(&name))
    }

    pub(crate) fn occupant(&self, name: &SlotName) -> Occupant {
        let path = self.dir.join(name.as_ref() as &OsStr);
        if let Some(entry) = self.entry(name.as_ref()) {
            Occupant::Slot(entry.entry)
        } else if path.exists() {
            Occupant::Unknown
        } else if path.is_symlink() {
            Occupant::DanglingLink
        } else {
            Occupant::Nobody
        }
    }

    pub(crate) fn remove(&self, name: &OsStr) -> Result<(), SlotError> {
        for path in [self.note(name), self.start(name), self.dir.join(name)] {
            if let Err(error) = fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(self.cannot_write());
            }
        }
        Ok(())
    }

    pub(crate) fn publish(
        &self,
        lock: &FolderLock,
        name: &SlotName,
        pid: ProcessId,
    ) -> Result<Option<File>, SlotError> {
        let draft = self.dir.join(format!(".slot.{}", self.own_id));
        let slot = self.dir.join(name.as_ref() as &OsStr);
        let result = publish_pid(lock, pid, &draft, &slot);
        if !matches!(result, Ok(Some(_))) {
            let _ = fs::remove_file(draft);
        }
        result.map_err(|error| {
            if Errno::from_io_error(&error).is_some_and(unsupported) {
                SlotError::UnsupportedRename(self.dir.clone())
            } else {
                SlotError::CannotPublish(slot)
            }
        })
    }

    pub(crate) fn owns(&self, name: &SlotName, pid: ProcessId, file: &File) -> bool {
        same_file(file, &self.dir.join(name.as_ref() as &OsStr))
            && self.occupant(name).pid() == Some(pid)
    }

    pub(crate) fn save_note(&self, name: &SlotName, note: &Note) {
        // A job runs without its note when the note cannot be saved.
        let _ = save(&self.note(name.as_ref()), &format!("{note}\n"));
    }

    pub(crate) fn save_start(&self, name: &SlotName, pid: ProcessId, start: &str) -> bool {
        save(&self.start(name.as_ref()), &format!("{pid} {start}\n")).is_ok()
    }

    pub(crate) fn saved_start(&self, name: &SlotName) -> Option<SavedStart> {
        read_sidecar(&self.start(name.as_ref()))?.parse().ok()
    }

    /// Appends with one write, so lines of jobs that end together stay whole.
    pub(crate) fn append_event(&self, line: &str) {
        let path = self.dir.join(".events");
        if fs::metadata(&path).map_or(0, |file| file.len()) > EVENTS_MAX_BYTES {
            return;
        }
        let file = fs::OpenOptions::new().append(true).create(true).open(path);
        // Events are news only: a job never fails because of them.
        let _ = file.and_then(|mut file| file.write_all(line.as_bytes()));
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::thread;

    use tempfile::TempDir;

    use super::*;
    use crate::external::machine::Machine;

    const DEAD: &str = "999999999";

    struct Folder {
        files: SlotFolder,
        dir: TempDir,
    }

    impl Folder {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let files = SlotFolder::new(dir.path().to_owned());
            Self { files, dir }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn add_lock(&self, pid: &str) {
            fs::create_dir(self.path(".lock")).unwrap();
            fs::write(self.path(".lock/pid"), pid).unwrap();
            fs::write(self.path(".lock/started"), "1\n").unwrap();
        }

        fn lock_after(&self, age: Duration) -> Result<LockAttempt, SlotError> {
            self.files.try_lock(SystemTime::now() + age, &Machine)
        }

        fn is_locked_after(&self, age: Duration) -> bool {
            matches!(self.lock_after(age), Ok(LockAttempt::Busy))
        }
    }

    #[test]
    fn lock_is_exclusive_until_dropped() {
        let folder = Folder::new();
        let Ok(LockAttempt::Acquired(lock)) = folder.lock_after(Duration::ZERO) else {
            panic!("the first attempt gets the lock");
        };
        let pid = fs::read_to_string(folder.path(".lock/pid")).unwrap();
        assert_eq!(pid, format!("{}\n", std::process::id()));
        assert!(folder.is_locked_after(Duration::from_hours(1)));
        drop(lock);
        assert!(!folder.path(".lock").exists());
    }

    #[test]
    fn kernel_lock_requires_a_regular_file() {
        let f = Folder::new();
        let path = f.path(".lock.rust");
        fs::write(f.path("target"), "").unwrap();
        symlink(f.path("target"), &path).unwrap();
        assert!(f.files.exclusive().is_err());
        fs::remove_file(&path).unwrap();
        fs::create_dir(path).unwrap();
        assert!(f.files.exclusive().is_err());
    }

    #[test]
    fn read_only_kernel_lock_still_excludes_contenders() {
        let f = Folder::new();
        let path = f.path(".lock.rust");
        fs::write(&path, "").unwrap();
        fs::set_permissions(path, PermissionsExt::from_mode(0o444)).unwrap();
        let _lock = f.files.exclusive().unwrap().unwrap();
        assert!(f.files.exclusive().unwrap().is_none());
    }

    #[test]
    fn unsupported_rename_names_the_required_feature() {
        let f = Folder::new();
        for errno in [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::INVAL] {
            let Err(error) = f.files.rename_failure(errno) else {
                panic!()
            };
            assert_eq!(error.exit_code(), 73);
            assert!(error.to_string().contains("no-replace rename"));
        }
    }

    #[test]
    fn release_requires_an_unused_destination() {
        let f = Folder::new();
        let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
            panic!()
        };
        fs::create_dir(f.path(&format!(".lock.stale.{}", std::process::id()))).unwrap();
        drop(lock);
        assert!(f.path(".lock/pid").exists());
    }

    #[test]
    fn release_preserves_a_lock_swapped_during_rename() {
        let f = Folder::new();
        let path = f.path(".lock");
        f.add_lock(DEAD);
        let directory = File::open(&path).unwrap();
        let owner = LockOwner::read(&path);
        fs::rename(&path, f.path(".previous")).unwrap();
        f.add_lock(DEAD);
        assert!(!clear(&path, &directory, &owner).unwrap());
        let replacement = File::open(&path).unwrap();
        fs::write(path.join("started"), "2").unwrap();
        assert!(!clear(&path, &replacement, &owner).unwrap());
        assert_eq!(fs::read_to_string(path.join("started")).unwrap(), "2");
    }

    #[test]
    fn lock_of_a_dead_holder_is_taken_over() {
        let folder = Folder::new();
        folder.add_lock(DEAD);
        assert!(!folder.is_locked_after(Duration::ZERO));
        assert!(!folder.path(".lock").exists());
    }

    #[test]
    fn lock_without_a_holder_is_taken_over_when_old() {
        let folder = Folder::new();
        fs::create_dir(folder.path(".lock")).unwrap();
        assert!(folder.is_locked_after(Duration::from_secs(20)));
        assert!(!folder.is_locked_after(Duration::from_secs(40)));
    }

    #[test]
    fn only_one_process_clears_a_dead_lock() {
        let folder = Folder::new();
        folder.add_lock(DEAD);
        fs::create_dir(folder.path(".lock-reclaim")).unwrap();
        assert!(folder.is_locked_after(Duration::from_secs(20)));
        assert!(!folder.is_locked_after(Duration::from_secs(40)));
    }

    #[test]
    fn stale_observer_excludes_a_second_reclaimer_through_publication() {
        use std::sync::mpsc::sync_channel;
        let f = Folder::new();
        fs::create_dir(f.path(".lock")).unwrap();
        let now = SystemTime::now() + Duration::from_secs(40);
        let observer = f.files.exclusive().unwrap().unwrap();
        assert!(age(&f.path(".lock"), now).unwrap() > LOCK_MAX_AGE);
        let (resume, barrier) = sync_channel(1);
        let (result, attempt) = sync_channel(2);
        let contender = SlotFolder::new(f.dir.path().to_owned());
        let limit = Duration::from_secs(5);
        thread::spawn(move || {
            let busy = || matches!(contender.try_lock(now, &Machine), Ok(LockAttempt::Busy));
            result.send(busy()).unwrap();
            barrier.recv_timeout(limit).unwrap();
            result.send(busy()).unwrap();
        });
        assert!(attempt.recv_timeout(limit).unwrap());
        let Ok(LockAttempt::Acquired(lock)) = f.files.acquire(now, &Machine, observer) else {
            panic!()
        };
        assert!(lock.held());
        fs::rename(f.path(".lock"), f.path(".lost")).unwrap();
        resume.send(()).unwrap();
        assert!(attempt.recv_timeout(limit).unwrap());
        let name = "a-job".parse().unwrap();
        assert!(
            f.files
                .publish(&lock, &name, ProcessId::own())
                .unwrap()
                .is_none()
        );
        drop(lock);
        assert!(!f.is_locked_after(Duration::ZERO));
    }

    fn prepare_reclaim_barrier(home: &Path) {
        fs::create_dir(home).unwrap();
        let shim = |name: &str, body: &str| {
            let path = home.join(name);
            fs::write(
                &path,
                format!("#!/bin/bash\n{body}\nexec /bin/{name} \"$@\"\n"),
            )
            .unwrap();
            fs::set_permissions(path, PermissionsExt::from_mode(0o700)).unwrap();
        };
        shim(
            "cat",
            r#"if [[ $1 == */.lock/pid && ! -e $HOME/released ]]; then
    /bin/mv "$ORCH_HEAVY_SLOTS_DIR/.lock" "$HOME/released"
fi"#,
        );
        shim(
            "mkdir",
            r#"if [[ $1 == */.lock-reclaim ]]; then
    touch "$HOME/stale"
    until [[ -e $HOME/go ]]; do (( SECONDS < 10 )) || exit 1; done
fi"#,
        );
    }

    fn old_contender(home: &Path, slots: &Path) -> std::process::Child {
        use std::process::Command;
        Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/heavy-slot"))
            .env("HOME", home)
            .env_remove("ORCH_CONFIG")
            .env("ORCH_HEAVY_SLOTS_DIR", slots)
            .env("ORCH_HEAVY_SLOTS_MAX", "1")
            .env(
                "PATH",
                format!("{}:{}", home.display(), std::env::var("PATH").unwrap()),
            )
            .args(["take", "b-job", "--wait-max", "0", "--", "true"])
            .spawn()
            .unwrap()
    }

    fn finish_old_take(mut old: std::process::Child) -> std::process::ExitStatus {
        let start = std::time::Instant::now();
        loop {
            if let Some(status) = old.try_wait().unwrap() {
                return status;
            }
            if start.elapsed() > Duration::from_secs(15) {
                let _ = old.kill();
                panic!("old take timed out");
            }
            thread::yield_now();
        }
    }

    #[test]
    fn old_empty_owner_reclaim_cannot_displace_a_fresh_rust_lock() {
        use std::time::Instant;
        let f = Folder::new();
        f.add_lock(&std::process::id().to_string());
        let home = f.path(".home");
        prepare_reclaim_barrier(&home);
        let old = old_contender(&home, f.dir.path());
        let start = Instant::now();
        while !home.join("stale").exists() {
            assert!(start.elapsed() < Duration::from_secs(10));
            thread::yield_now();
        }
        let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
            panic!()
        };
        fs::write(home.join("go"), "").unwrap();
        let status = finish_old_take(old);
        assert_eq!(status.code(), Some(75));
        assert!(lock.held());
        let name = "a-job".parse().unwrap();
        f.files
            .publish(&lock, &name, ProcessId::own())
            .unwrap()
            .unwrap();
        assert_eq!(f.files.entries().unwrap().len(), 1);
    }

    #[test]
    fn publication_never_replaces_an_empty_folder() {
        let f = Folder::new();
        fs::create_dir(f.path(".lock")).unwrap();
        let result = f.files.own_lock(
            f.path(".lock"),
            SystemTime::now(),
            File::create(f.path(".lock.rust")).unwrap(),
        );
        assert!(matches!(result, Ok(LockAttempt::Busy)));
        assert!(!f.path(".lock/pid").exists());
    }

    #[test]
    fn reclaim_checks_directory_owner_and_age_again() {
        let f = Folder::new();
        f.add_lock("");
        let lock = f.path(".lock");
        let original = File::open(&lock).unwrap();
        let owner = LockOwner::read(&lock);
        let now = SystemTime::now();
        let old = now + Duration::from_secs(40);
        fs::create_dir(f.path(&format!(".lock.stale.{}", std::process::id()))).unwrap();
        let reclaim = |time| SlotFolder::reclaim(&lock, &original, &owner, time, &Machine).unwrap();
        assert!(!reclaim(now));
        fs::write(lock.join("started"), "2").unwrap();
        assert!(!reclaim(old));
        fs::rename(&lock, f.path(".previous")).unwrap();
        f.add_lock("");
        assert!(!reclaim(old));
    }

    #[test]
    fn drop_leaves_a_different_directory_with_identical_owner() {
        let f = Folder::new();
        let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
            panic!()
        };
        fs::rename(f.path(".lock"), f.path(".displaced")).unwrap();
        f.add_lock(&lock.owner.pid.to_string());
        fs::write(f.path(".lock/started"), &lock.owner.started).unwrap();
        assert!(!lock.held());
        drop(lock);
        assert!(f.path(".lock/pid").exists());
    }

    #[test]
    fn drop_leaves_a_replacement_owner_alone() {
        let f = Folder::new();
        let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
            panic!()
        };
        fs::write(f.path(".lock/started"), "changed").unwrap();
        assert!(!lock.held());
        drop(lock);
        assert!(f.path(".lock/pid").exists());
    }

    #[test]
    fn file_in_place_of_a_lock_is_reported() {
        for name in [".lock", ".lock-reclaim"] {
            let folder = Folder::new();
            if name == ".lock-reclaim" {
                folder.add_lock(DEAD);
            }
            fs::write(folder.path(name), "").unwrap();
            let Ok(LockAttempt::NotAFolder(path)) = folder.lock_after(Duration::ZERO) else {
                panic!("{name} is no folder");
            };
            assert_eq!(path, folder.path(name));
        }
    }

    #[test]
    fn read_only_folder_is_reported_at_once() {
        let folder = Folder::new();
        fs::set_permissions(folder.dir.path(), PermissionsExt::from_mode(0o500)).unwrap();
        let error = folder.lock_after(Duration::ZERO).err().unwrap();
        fs::set_permissions(folder.dir.path(), PermissionsExt::from_mode(0o700)).unwrap();
        assert_eq!(error.exit_code(), 73);
        assert!(
            error
                .to_string()
                .ends_with("(sandbox?); run this command escalated")
        );
    }

    #[test]
    fn slot_publication_never_overwrites_a_competitor() {
        let f = Folder::new();
        let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
            panic!()
        };
        fs::write(f.path("a-job"), "42").unwrap();
        let name = "a-job".parse().unwrap();
        assert!(f.files.publish(&lock, &name, ProcessId::own()).is_err());
        assert_eq!(fs::read_to_string(f.path("a-job")).unwrap(), "42");
    }

    #[test]
    fn slot_is_saved_and_removed_with_its_details() {
        let folder = Folder::new();
        let name: SlotName = "a-job".parse().unwrap();
        let pid = ProcessId::new(12).unwrap();
        folder.files.save_note(&name, &Note::new("unit tests"));
        assert!(folder.files.save_start(&name, pid, "7.5"));
        let Ok(LockAttempt::Acquired(lock)) = folder.lock_after(Duration::ZERO) else {
            panic!()
        };
        folder.files.publish(&lock, &name, pid).unwrap().unwrap();

        assert_eq!(fs::read_to_string(folder.path("a-job")).unwrap(), "12\n");
        assert!(
            !folder
                .path(&format!(".slot.{}", std::process::id()))
                .exists()
        );
        check_details(&folder.files, &name, pid);
        folder.files.remove(name.as_ref()).unwrap();
        assert!(matches!(folder.files.occupant(&name), Occupant::Nobody));
        assert!(!folder.path(".notes/a-job").exists());
        assert!(!folder.path(".ids/a-job").exists());
    }

    fn check_details(files: &SlotFolder, name: &SlotName, pid: ProcessId) {
        let entries = files.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            files.read_note(&entries[0].name).as_deref(),
            Some("unit tests")
        );
        let saved = files.saved_start(name).unwrap();
        assert_eq!(saved.pid, PidField::Valid(pid));
        assert_eq!(saved.start, "7.5");
    }

    #[test]
    fn failed_reads_reserve_only_regular_files_that_still_exist() {
        let f = Folder::new();
        let path = f.path("a-job");
        let modified = |error| unreadable_modified(&path, error);
        assert_eq!(modified(ErrorKind::PermissionDenied), None);
        fs::create_dir(&path).unwrap();
        assert_eq!(modified(ErrorKind::PermissionDenied), None);
        fs::remove_dir(&path).unwrap();
        fs::write(&path, "12").unwrap();
        assert_eq!(modified(ErrorKind::NotFound), None);
        assert_eq!(modified(ErrorKind::InvalidData), None);
        assert_eq!(
            modified(ErrorKind::PermissionDenied),
            Some(path.metadata().unwrap().modified().unwrap())
        );
    }

    #[test]
    fn nonregular_files_are_rejected_before_reading() {
        let error = read_regular(Path::new("/dev/null"), 256, OFlags::empty()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn linked_notes_and_identities_are_ignored() {
        let f = Folder::new();
        for dir in [".notes", ".ids"] {
            fs::create_dir(f.path(dir)).unwrap();
            symlink(f.path("a-job"), f.path(&format!("{dir}/a-job"))).unwrap();
        }
        fs::write(f.path("a-job"), "12 34").unwrap();
        assert!(f.files.read_note(OsStr::new("a-job")).is_none());
        assert!(f.files.saved_start(&"a-job".parse().unwrap()).is_none());
    }

    #[test]
    fn removed_link_keeps_its_target() {
        let folder = Folder::new();
        let target = tempfile::NamedTempFile::new().unwrap();
        symlink(target.path(), folder.path("a-link")).unwrap();
        symlink("nowhere", folder.path("a-dangling")).unwrap();
        let occupant = |name: &str| folder.files.occupant(&name.parse().unwrap());
        assert!(matches!(
            occupant("a-link"),
            Occupant::Slot(Entry::Readable { is_link: true, .. })
        ));
        assert!(matches!(occupant("a-dangling"), Occupant::DanglingLink));
        folder.files.remove(OsStr::new("a-link")).unwrap();
        assert!(target.path().exists());
    }

    fn append_lines(files: &SlotFolder, line: &str) {
        for _ in 0..25 {
            files.append_event(line);
        }
    }

    #[test]
    fn events_of_many_jobs_stay_whole() {
        let folder = Folder::new();
        let line = format!("{}\n", "n".repeat(120));
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| append_lines(&folder.files, &line));
            }
        });
        let events = fs::read_to_string(folder.path(".events")).unwrap();
        assert_eq!(events, line.repeat(200));
    }

    #[test]
    fn full_event_file_takes_no_more_lines() {
        let folder = Folder::new();
        for (size, grows) in [(64 * 1024, true), (64 * 1024 + 1, false)] {
            fs::write(folder.path(".events"), vec![b'x'; size]).unwrap();
            folder.files.append_event("line\n");
            let after = fs::read(folder.path(".events")).unwrap().len();
            assert_eq!(after > size, grows);
        }
    }
}
