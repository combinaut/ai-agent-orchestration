mod guards;

use super::*;
use crate::{
    domain::remote::agents::{AgentRow, AgentState, AgentsSnapshot, AiFamily, Role, SourceStatus},
    external::remote::pages,
    watchers::remote::{AgentsHub, Collected, MultiSource, Source},
};

fn sample_snapshot(name: &str, now_utc: u64) -> AgentsSnapshot {
    AgentsSnapshot {
        rev: 0,
        captured_utc: now_utc,
        status: SourceStatus::Live,
        coordinator: Some(AgentRow {
            id: "a0".into(),
            name: name.into(),
            role: Role::Coordinator,
            owner_name: None,
            state: AgentState::Working,
            family: AiFamily::Claude,
            model: Some("claude-opus-4-6".into()),
            band: 7,
        }),
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    }
}

fn build_own(
    addr: SocketAddr,
    home: &tempfile::TempDir,
    source: MultiSource,
    stream_max: Duration,
) -> (Own, AgentsHub) {
    let site = Site::new(addr.port(), Some((HOST.into(), "owner@example.org".into()))).unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let file = || DeviceFile::new(folder.clone(), HOST.into());
    let log = Log::new(folder.clone(), MAX_PAGES).into();
    let name = Some("Phone 1".parse().unwrap());
    let (auth, code) = auth::Auth::new(phone(1).site(), file(), log, name, clock::now()).unwrap();
    let hub = AgentsHub::start_all(
        source,
        crate::watchers::remote::Renderers {
            agents: Arc::new(pages::agents::fragment),
            todo: Arc::new(pages::todo::fragment),
            prs: Arc::new(pages::prs::fragment),
            machine: Arc::new(pages::machine::fragment),
        },
        Duration::from_millis(50),
        Arc::new(|| 1_767_180_000),
    );
    let app = http::App::with_agents(site, auth, hub.clone(), stream_max);
    let own = Own {
        code: code.unwrap().to_string(),
        file: file(),
        path: home.path().join("remote/devices.json"),
        app,
    };
    (own, hub)
}

fn run_agents(
    source: Source,
    stream_max: Duration,
    test: impl FnOnce(SocketAddr, &Own) + Send + 'static,
) {
    run_multi(
        Box::new(move |now, _| Collected {
            agents: source(now),
            todo: Ok(crate::domain::remote::todo::empty(now)),
            prs: Some(Ok(crate::domain::remote::prs::empty(now))),
            machine: Some(Ok(crate::domain::remote::machine::empty(now))),
        }),
        stream_max,
        test,
    );
}

fn run_multi(
    source: MultiSource,
    stream_max: Duration,
    test: impl FnOnce(SocketAddr, &Own) + Send + 'static,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let listener = bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (own, hub) = build_own(addr, &home, source, stream_max);
        let follow = tokio::spawn(own.app.clone().follow_devices());
        let server = tokio::spawn(accept(listener, http::router(own.app.clone())));
        tokio::task::spawn_blocking(move || test(addr, &own))
            .await
            .unwrap();
        server.abort();
        follow.abort();
        hub.stop();
    });
}

fn open_stream(addr: SocketAddr, cookie: &str) -> Client {
    stream_request(addr, cookie, "/agents/stream")
}

fn stream_request(addr: SocketAddr, cookie: &str, path: &str) -> Client {
    let mut stream = connect(addr);
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}Cookie: {cookie}\r\n\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    stream
}

fn read_until(stream: &mut Client, needle: &str) -> String {
    let mut data = String::new();
    let mut buf = [0u8; 4096];
    while !data.contains(needle) {
        let Ok(n) = stream.read(&mut buf) else { break };
        if n == 0 {
            break;
        }
        data.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    data
}

#[test]
fn agents_css_csp_and_page_render() {
    let source: Source = Arc::new(|t| Ok(sample_snapshot("Coordinator", t)));
    run_agents(source, Duration::from_millis(350), |addr, own| {
        let css = get(addr, "app.css", HOST, LOGIN);
        assert_eq!(status(&css), "200");
        assert!(css.contains("style-src 'self'"), "{css}");
        assert!(!css.contains("unsafe-inline"), "{css}");
        assert!(css.contains(".b7{--hue:#23867e}"));

        let browser = Browser::signed_in(addr, own);
        let page = browser.get("agents");
        assert_eq!(status(&page), "200");
        assert!(page.contains("Coordinator"));
        assert!(page.contains("claude-opus-4-6"));
        assert!(!page.contains("style="));
    });
}

#[test]
fn stream_caps_and_idle_timer_stay_untouched() {
    let source: Source = Arc::new(|t| Ok(sample_snapshot("Coordinator", t)));
    run_agents(source, Duration::from_millis(350), |addr, own| {
        let browser = Browser::signed_in(addr, own);
        own.app
            .sessions
            .sessions()
            .unwrap()
            .age(Duration::from_secs(120));
        let mut s1 = open_stream(addr, &browser.cookie);
        let chunk = read_until(&mut s1, "Coordinator");
        assert!(chunk.starts_with("HTTP/1.1 200") && chunk.contains("event: agents\n"));
        assert_eq!(status(&browser.get("agents/stream")), "429");
        let _ = s1.read_to_end(&mut Vec::new());

        own.app
            .sessions
            .sessions()
            .unwrap()
            .age(Duration::from_secs(178));
        let mut s2 = open_stream(addr, &browser.cookie);
        assert!(read_until(&mut s2, "Coordinator").contains("event: agents\n"));
        std::thread::sleep(Duration::from_millis(2200));
        let start = browser.get("");
        assert_eq!(status(&start), "200", "{start}");
        assert!(start.contains("id=\"login\""), "{start}");
    });
}

#[test]
fn lock_out_closes_open_stream_with_locked_event() {
    let source: Source = Arc::new(|t| Ok(sample_snapshot("Coordinator", t)));
    run_agents(source, Duration::from_secs(30), |addr, own| {
        let browser = Browser::signed_in(addr, own);
        let mut stream = open_stream(addr, &browser.cookie);
        let first = read_until(&mut stream, "Coordinator");
        assert!(first.contains("event: agents\n"), "{first}");
        remove(&own.file, "Phone 1");
        let closed = read_until(&mut stream, "event: locked");
        assert!(closed.contains("event: locked\n"), "{closed}");
    });
}
