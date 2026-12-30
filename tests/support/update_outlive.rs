use super::{
    DIRECT, Kit,
    popup::start,
    script,
    terminal::{Screen, picture, restored, terminal},
};
use rustix::termios::tcgetattr;
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn pause_download(kit: &Kit) {
    let paused = super::CURL.replace(
        r#"/bin/cat "$HOME/download""#,
        r#": > "$HOME/downloading"
end=$(( $(/bin/date +%s) + 20 ))
while [ ! -e "$HOME/release-download" ]; do
    [ -d "$HOME" ] && [ "$(/bin/date +%s)" -lt "$end" ] || exit 1
    /bin/sleep 0.05
done
/bin/cat "$HOME/download""#,
    );
    script(&kit.file("curl"), &paused);
}

fn wait_for(predicate: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !predicate() {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "timed out waiting for {what}");
        std::thread::park_timeout(left.min(Duration::from_millis(20)));
    }
}

fn lock_is_free(path: &Path) -> bool {
    let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(path) else {
        return false;
    };
    file.try_lock().is_ok()
}

fn start_and_close_mid_update(kit: &Kit) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    let child = start(kit, "update", &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Update now");
    master.write_all(b"u").unwrap();
    screen.wait_for(&mut master, "You can close this. The update keeps going.");
    wait_for(|| kit.file("downloading").exists(), "download start");
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .success()
    );
    restored(&slave, &before);
}

fn verify_reopened_shows_busy(kit: &Kit) {
    let (mut master, slave) = terminal();
    let second = start(kit, "update", &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "An update is already running.");
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(
        second
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .success()
    );
}

#[test]
fn update_job_outlives_popup_closed_with_escape() {
    let kit = Kit::new(DIRECT);
    pause_download(&kit);
    start_and_close_mid_update(&kit);
    verify_reopened_shows_busy(&kit);

    fs::write(kit.file("release-download"), "go\n").unwrap();
    let lock = kit.file(".orch/state/update.lock");
    let notes_path = kit.file(".claude/coordinator/notes.md");
    wait_for(
        || {
            fs::read_to_string(kit.file("calls")).is_ok_and(|c| c.contains("refreshed\n"))
                && notes_path.exists()
                && lock_is_free(&lock)
        },
        "background update completion",
    );

    assert_eq!(
        fs::read(&kit.exe).unwrap(),
        fs::read(kit.file("download")).unwrap()
    );
    let version = Command::new(&kit.exe).arg("--version").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        "orch 99.0.0"
    );
    assert!(!kit.file(".orch/state/update.refresh").exists());
    assert!(kit.exe.with_extension("previous").exists());
    let notes = fs::read_to_string(&notes_path).unwrap();
    assert!(notes.contains("orch updated to v99.0.0"), "{notes}");
}

#[test]
fn equal_length_different_content_is_installed() {
    let kit = Kit::new(DIRECT);
    let download = kit.file("download");
    fs::OpenOptions::new()
        .write(true)
        .open(&download)
        .unwrap()
        .set_len(kit.exe.metadata().unwrap().len())
        .unwrap();
    kit.run("apply", true);
    assert!(fs::read(&kit.exe).unwrap() == fs::read(download).unwrap());
}
