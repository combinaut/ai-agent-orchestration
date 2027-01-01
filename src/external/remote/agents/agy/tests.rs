use super::*;
use serde_json::json;
use std::time::Duration;

const A: &str = "00000000-0000-4000-8000-00000000000a";
const B: &str = "00000000-0000-4000-8000-00000000000b";
fn agent(pane: &str) -> Value {
    json!({"agent":"agy","pane_id":pane,"cwd":"/same"})
}
fn process(pane: &str, pid: u32) -> Value {
    json!({"pane_id":pane,"foreground_processes":[{"name":"agy","pid":pid}]})
}
fn lock(pid: u32, sid: &str) -> Vec<u8> {
    format!("p{pid}\0cagy\0\nf9\0n/root/presence/{sid}.lock\0\n").into_bytes()
}

#[test]
fn agy_matches_panes_in_one_folder_and_tracks_clear_and_resume() {
    let mut cache = Presence::default();
    let now = Instant::now();
    let mut probes = 0;
    for (second, first) in [(0, A), (1, A), (4, B), (8, A)] {
        let mut agents = [agent("one"), agent("two")];
        cache.resolve(
            &mut agents,
            Path::new("/root"),
            now + Duration::from_secs(second),
            |p| Some(process(p, if p == "one" { 1 } else { 2 })),
            |pid| {
                probes += 1;
                Some(lock(pid, [first, B][pid as usize - 1]))
            },
        );
        assert_eq!(agents[0]["agent_session"]["value"], first);
        assert_eq!(agents[1]["agent_session"]["value"], B);
    }
    assert_eq!(probes, 6);
}

#[test]
fn agy_drops_a_cached_session_when_foreground_changes() {
    let mut cache = Presence::default();
    let now = Instant::now();
    for (pid, id) in [(1, Some(A)), (2, None), (3, Some(B))] {
        let mut agents = [agent("one")];
        cache.resolve(
            &mut agents,
            Path::new("/root"),
            now,
            |p| Some(process(p, pid)),
            |p| id.map(|sid| lock(p, sid)),
        );
        assert_eq!(agents[0]["agent_session"]["value"].as_str(), id);
    }
}

#[test]
fn agy_requires_one_matching_foreground_process() {
    let mut child = process("one", 1);
    child["foreground_processes"][0]["name"] = json!("tool");
    let mut pair = process("one", 1);
    pair["foreground_processes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"pid":2,"name":"agy"}));
    for info in [process("other", 1), child, pair, process("one", 0)] {
        assert_eq!(foreground(&info, "one"), None);
    }
}

#[test]
fn agy_requires_one_open_lock() {
    let pair = [
        lock(1, A),
        format!("f8\0n/root/presence/{B}.lock\0\n").into_bytes(),
    ]
    .concat();
    for files in [
        lock(2, A),
        lock(1, "bad"),
        pair,
        format!("p1\0ctool\0\nf9\0n/root/presence/{A}.lock\0\n").into_bytes(),
        format!("p1\0cagy\0\nf9\0n/other/presence/{A}.lock\0\n").into_bytes(),
        format!("p1\0cagy\0\nf9\0n/root/presence/{A}.txt\0\n").into_bytes(),
        vec![],
    ] {
        assert_eq!(identify(&files, 1, Path::new("/root")), None);
    }
}

#[test]
fn agy_limits_probes_per_poll() {
    let mut agents = (1..=300).map(|i| agent(&i.to_string())).collect::<Vec<_>>();
    let mut probes = 0;
    let mut cache = Presence::default();
    let now = Instant::now();
    cache.resolve(
        &mut agents,
        Path::new("/root"),
        now,
        |p| {
            probes += 1;
            Some(process(p, 1))
        },
        |_| None,
    );
    cache.resolve(
        &mut agents[..1],
        Path::new("/root"),
        now + Duration::from_secs(4),
        |p| Some(process(p, 1)),
        |pid| Some(lock(pid, A)),
    );
    assert_eq!(agents[0]["agent_session"]["value"], A);
    assert_eq!(probes, 4);
}

#[test]
fn agy_skips_other_runtimes_and_reported_sessions() {
    let mut agents = [
        json!({"agent":"claude","pane_id":"a"}),
        json!({"agent":"codex","pane_id":"b"}),
        json!({"agent":"agy","pane_id":"c","agent_session":{"value":A}}),
    ];
    Presence::default().resolve(
        &mut agents,
        Path::new("/root"),
        Instant::now(),
        |_| panic!("unexpected lookup"),
        |_| None,
    );
    assert_eq!(agents[2]["agent_session"]["value"], A);
}

mod descriptors;
mod polling;
use super::files::{identify, lsof, proc_session};

impl Presence {
    fn resolve(
        &mut self,
        agents: &mut [Value],
        root: &Path,
        now: Instant,
        info: impl FnMut(&str) -> Option<Value>,
        mut files: impl FnMut(u32) -> Option<Vec<u8>>,
    ) {
        self.poll(agents, &HashSet::new(), now, info, |pid| {
            files(pid)
                .map(|bytes| identify(&bytes, pid, root))
                .ok_or(())
        });
    }
}

#[test]
fn a_shell_clears_the_cached_conversation() {
    let shell = json!({"pane_id":"one","foreground_processes":[{"name":"zsh","pid":1}]});
    check_foreground([(Some(process("one", 1)), Some(A)), (Some(shell), None)]);
}

#[test]
fn failed_process_info_gets_one_retry() {
    let agy = Some(process("one", 1));
    check_foreground([
        (agy.clone(), Some(A)),
        (None, Some(A)),
        (Some(process("one", 2)), None),
        (agy.clone(), Some(A)),
        (None, Some(A)),
        (agy, Some(A)),
        (None, Some(A)),
        (None, None),
    ]);
}

fn check_foreground(turns: impl IntoIterator<Item = (Option<Value>, Option<&'static str>)>) {
    let mut cache = Presence::default();
    let now = Instant::now();
    for (info, expected) in turns {
        let mut rows = [agent("one")];
        cache.poll(
            &mut rows,
            &HashSet::new(),
            now,
            |_| info.clone(),
            |pid| (pid == 1).then(|| Some(A.to_owned())).ok_or(()),
        );
        assert_eq!(rows[0]["agent_session"]["value"].as_str(), expected);
    }
}
