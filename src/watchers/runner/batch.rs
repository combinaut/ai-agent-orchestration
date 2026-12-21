use super::{AtomicBool, Duration, Mode, Ordering, Path, Result, scan, watch};

const MODES: [Mode; 8] = [
    Mode::Context,
    Mode::Workers,
    Mode::Hog,
    Mode::Balance,
    Mode::Host,
    Mode::Audit,
    Mode::Todo,
    Mode::Answers,
];

pub(super) fn run(mode: Mode, dir: &Path, stop: &AtomicBool) -> Result<()> {
    let preview = mode == Mode::Cycle;
    let target = if preview {
        dir.join("preview")
    } else {
        dir.to_owned()
    };
    std::fs::create_dir_all(&target)?;
    let result = each(stop, preview, |item| {
        scan(
            item,
            &target,
            stop,
            Duration::from_secs(item.timing().1),
            None,
            preview || item == Mode::Answers,
        )
    });
    if preview {
        let mut store = watch::Store::open(&target)?;
        store.preview = true;
        store.sync_cursor(jiff::Timestamp::now().as_second(), true)?;
    }
    result
}

fn each(stop: &AtomicBool, preview: bool, mut check: impl FnMut(Mode) -> Result<()>) -> Result<()> {
    let mut result = Ok(());
    let action = if preview { "preview" } else { "check" };
    for mode in MODES {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if let Err(e) = check(mode) {
            eprintln!("{} {action} failed: {e}", mode.name());
            result = Err(e);
        }
    }
    result
}

#[test]
fn all_modes_once_even_after_failure() {
    for (preview, fail) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut seen = Vec::new();
        let result = each(&AtomicBool::new(false), preview, |mode| {
            seen.push(mode.name());
            (!fail || mode != Mode::Hog)
                .then_some(())
                .ok_or_else(|| super::Error::Invalid("fixture".into()))
        });
        assert_eq!(result.is_err(), fail);
        assert_eq!(
            seen.join(" "),
            "context workers hog balance host audit todo answers"
        );
    }
}
