use std::fs;
use std::io::Write;

use super::SlotFolder;

const EVENTS_MAX_BYTES: u64 = 64 * 1024;

impl SlotFolder {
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
    use std::thread;

    use super::super::fixture::Folder;
    use super::*;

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
