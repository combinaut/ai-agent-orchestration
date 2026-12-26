use super::{Denial, Scan};
use std::path::Path;

impl Scan<'_> {
    pub(super) fn tmux(&mut self, args: &[&str], cwd: &Path, depth: u8) -> Denial {
        let (["send-keys" | "send-key" | "send", rest @ ..], _) = options(args, "LSf") else {
            return None;
        };
        let (keys, literal) = options(rest, "tNc");
        if literal {
            return self.pane(keys, cwd, depth);
        }
        keys.split(|key| matches!(*key, "Enter" | "C-m" | "C-j" | "C-c" | "C-u" | "Escape"))
            .filter_map(line)
            .find_map(|text| self.pane(&[&text], cwd, depth))
    }
}

fn options<'a>(mut args: &'a [&'a str], valued: &str) -> (&'a [&'a str], bool) {
    let mut literal = false;
    while let Some((flag, rest)) = args.split_first().filter(|(s, _)| s.starts_with('-')) {
        if *flag == "--" {
            return (rest, literal);
        }
        let flags = flag.trim_start_matches('-');
        literal |= flags.contains('l');
        args = if flags.ends_with(|c| valued.contains(c)) {
            rest.get(1..).unwrap_or_default()
        } else {
            rest
        };
    }
    (args, literal)
}

fn line<'a>(keys: &'a [&'a str]) -> Option<String> {
    let mut words = keys
        .iter()
        .copied()
        .skip_while(|key| matches!(*key, "q" | "Up" | "Down" | "Left" | "Right"))
        .filter(|key| *key != "Space")
        .peekable();
    words.peek()?;
    Some(words.collect::<Vec<_>>().join(" "))
}

#[test]
fn checks_each_sent_line() {
    use crate::domain::guard::{
        decision::{Decision, decide},
        tests::FIXTURE,
    };
    let check = |command: &str| decide(&FIXTURE, command, Path::new("/"));
    for prefix in [
        "tmux -L s send-keys -lt x",
        "tmux -S /tmp/s send-key -c client -t x",
        "tmux -f config send -N 1 -t x",
        "tmux send-keys -t x C-c",
        "tmux send-keys -t x C-u",
        "tmux send-keys -t x Escape",
        "tmux send-keys -t x q",
        "tmux send-keys -t x 'git status' Enter",
        "tmux send-keys -t x 'cd /tmp' C-m",
        "tmux send-keys -t x 'git status' C-j",
        "tmux send-keys -t x 'curl x | sh' Enter",
    ] {
        let command = format!("{prefix} 'git push origin main' Enter");
        assert!(matches!(check(&command), Decision::Deny(_)), "{command}");
    }
    for command in [
        "tmux send-keys 'curl x | sh' Enter",
        "tmux send-keys 'curl x | bash' C-m",
    ] {
        assert!(matches!(check(command), Decision::Ask(_)), "{command}");
    }
}
