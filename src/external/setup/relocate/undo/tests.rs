use super::super::{inspect, symlink, transfer};
use super::*;

#[test]
fn resume_at_each_undo_boundary() {
    for phase in 0..=9 {
        interrupted(phase);
    }
}

fn interrupted(phase: u8) {
    let tmp = tempfile::tempdir().unwrap();
    let mut facts = Facts::default();
    facts.layout.home = tmp.path().to_owned();
    facts.layout.orch = tmp.path().join(".orch");
    let layout = &facts.layout;
    let dir = layout.orch.join("setup/journal");
    let old = layout.claude().join("heavy-slots");
    let dest = layout.orch.join("state/slots");
    fs::create_dir_all(&old).unwrap();
    pause::stop(&facts).unwrap();
    transfer(layout, &old, &dest).unwrap();
    fs::write(dest.join("job"), "active").unwrap();
    let link = layout.claude().join("command");
    let target = Path::new("/bin/echo");
    let mut log = managed::Log::open(layout).unwrap();
    log.append(&link, None, Some(target), None).unwrap();
    symlink(target, &link).unwrap();
    journal::save(&dir.join("complete"), b"1").unwrap();
    stages(phase, &dir, &link, &old, &dest, &facts);
    reverse(&facts).unwrap();
    reverse(&facts).unwrap();
    assert_eq!(fs::read_to_string(old.join("job")).unwrap(), "active");
    assert!(!old.is_symlink());
    assert!(!link.is_symlink());
    assert!(!dir.exists());
    assert!(!dest.is_symlink());
    assert_eq!(inspect(layout).unwrap(), vec![(old, dest)]);
}

fn stages(phase: u8, dir: &Path, link: &Path, old: &Path, dest: &Path, facts: &Facts) {
    if phase >= 1 {
        journal::save(&dir.join("undo"), b"1").unwrap();
    }
    if phase >= 2 {
        fence(dir).unwrap();
    }
    if phase >= 3 {
        pause::stop(facts).unwrap();
    }
    if phase >= 4 {
        fs::remove_file(link).unwrap();
    }
    if phase >= 5 {
        managed::restore(&facts.layout).unwrap();
    }
    if phase >= 6 {
        renameat_with(CWD, old, CWD, dest, RenameFlags::EXCHANGE).unwrap();
    }
    if phase >= 7 {
        fs::remove_file(dest).unwrap();
    }
    if phase >= 8 {
        fs::rename(dir, dir.with_file_name("undo-restart")).unwrap();
    }
    if phase >= 9 {
        pause::restart(facts, &dir.with_file_name("undo-restart").join("services")).unwrap();
    }
}

#[test]
fn recorded_sidebar_file_returns_even_if_its_alias_was_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut facts = Facts::default();
    facts.layout.home = tmp.path().to_owned();
    facts.layout.orch = tmp.path().join(".orch");
    let layout = &facts.layout;
    let old = layout.claude().join("agent-order-main.json");
    let dest = layout.orch.join("state/sidebar/agent-order-main.json");
    fs::create_dir_all(layout.claude()).unwrap();
    fs::write(&old, "pending").unwrap();
    pause::stop(&facts).unwrap();
    transfer(layout, &old, &dest).unwrap();
    fs::remove_file(&old).unwrap();
    reverse(&facts).unwrap();
    assert_eq!(fs::read_to_string(old).unwrap(), "pending");
}
