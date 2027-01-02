use super::*;

pub(super) const HOST: &str = "test.example.ts.net";
pub(super) const ORIGIN: &str = "https://test.example.ts.net";
pub(super) const LOGIN: &str = "Tailscale-User-Login: owner@example.org\r\n";

pub(super) fn phone(seed: u8) -> Phone {
    Phone {
        seed,
        rp: HOST,
        origin: ORIGIN,
    }
}

/// What only the owner of the machine has.
pub(super) struct Own {
    pub(super) code: String,
    pub(super) file: DeviceFile,
    pub(super) path: PathBuf,
    pub(super) app: http::App,
}

pub(super) fn run(test: impl FnOnce(SocketAddr, &Own) + Send + 'static) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(4)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let listener = bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let site = Site::new(addr.port(), Some((HOST.into(), "owner@example.org".into()))).unwrap();
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path().join("remote")).unwrap();
        let file = || DeviceFile::new(folder.clone(), HOST.into());
        let log = Log::new(folder.clone(), MAX_PAGES).into();
        let name = Some("Phone 1".parse().unwrap());
        let (auth, code) =
            auth::Auth::new(phone(1).site(), file(), log, name, clock::now()).unwrap();
        let sessions = Store::open(folder.clone(), Stay::default(), &[]);
        let app = http::App::new(site, auth, sessions);
        let agents = app.agents.clone();
        let follow = tokio::spawn(app.clone().follow(|| None).unwrap());
        let own = Own {
            code: code.unwrap().to_string(),
            file: file(),
            path: home.path().join("remote/devices.json"),
            app: app.clone(),
        };
        let router = http::router(app);
        let server = tokio::spawn(accept(listener, router));
        client(move || test(addr, &own)).await;
        server.abort();
        follow.abort();
        agents.stop();
    });
}

pub(super) fn connect(addr: SocketAddr) -> Client {
    let stream = Client::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(12)))
        .unwrap();
    stream
}

pub(super) fn exchange(addr: SocketAddr, request: &str) -> String {
    let mut stream = connect(addr);
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

pub(super) fn get(addr: SocketAddr, path: &str, host: &str, login: &str) -> String {
    exchange(
        addr,
        &format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n{login}\r\n"),
    )
}

pub(super) struct Browser {
    pub(super) addr: SocketAddr,
    pub(super) origin: &'static str,
    pub(super) cookie: String,
    pub(super) token: String,
}

fn between<'a>(text: &'a str, start: &str, end: char) -> Option<&'a str> {
    text.split_once(start)?.1.split(end).next()
}

fn token(session: &str) -> String {
    json_body(session)["csrf"].as_str().unwrap().into()
}

impl Browser {
    pub(super) fn open(addr: SocketAddr) -> Self {
        let answer = get(addr, "api/session", HOST, LOGIN);
        Self {
            addr,
            origin: ORIGIN,
            cookie: between(&answer, "set-cookie: ", ';').unwrap().into(),
            token: token(&answer),
        }
    }

    /// Takes the cookie and the token of the session as it is now.
    pub(super) fn reload(&mut self) {
        let answer = self.get("api/session");
        if let Some(cookie) = between(&answer, "set-cookie: ", ';') {
            self.cookie = cookie.into();
        }
        self.token = token(&answer);
    }

    pub(super) fn get(&self, path: &str) -> String {
        self.get_from("none", path)
    }

    /// `site` says where the request comes from, as in Sec-Fetch-Site.
    pub(super) fn get_from(&self, site: &str, path: &str) -> String {
        let cookie = &self.cookie;
        let headers = format!("{LOGIN}Cookie: {cookie}\r\nSec-Fetch-Site: {site}\r\n");
        get(self.addr, path, HOST, &headers)
    }

    pub(super) fn post(&mut self, body: &Value) -> String {
        self.post_to("auth", body)
    }

    pub(super) fn post_to(&mut self, path: &str, body: &Value) -> String {
        let (origin, cookie, token) = (self.origin, &self.cookie, &self.token);
        let body = body.to_string();
        let response = exchange(
            self.addr,
            &format!(
                "POST /{path} HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}Cookie: {cookie}\r\nOrigin: {origin}\r\nX-CSRF: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        if let Some(cookie) = between(&response, "set-cookie: ", ';') {
            self.cookie = cookie.into();
        }
        response
    }
}

impl Browser {
    /// Pairs phone 1 and signs in with it.
    pub(super) fn signed_in(addr: SocketAddr, own: &Own) -> Self {
        let mut browser = Self::open(addr);
        let options = json_body(&browser.post(&json!({"pair": own.code})));
        let key: Value = phone(1).register(&options);
        assert_eq!(status(&browser.post(&json!({"register": key}))), "200");
        browser.sign_in(1);
        browser
    }

    /// `count` is the counter of phone 1.
    pub(super) fn sign_in(&mut self, count: u32) {
        let options = json_body(&self.post(&json!("login")));
        let answer: Value = phone(1).sign(challenge(&options), count, VERIFIED);
        assert_eq!(status(&self.post(&json!({"verify": answer}))), "200");
    }
}

pub(super) fn status(response: &str) -> &str {
    response.split(' ').nth(1).unwrap()
}

pub(super) fn json_body(response: &str) -> Value {
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

pub(super) async fn client(test: impl FnOnce() + Send + 'static) {
    let runtime = tokio::runtime::Handle::current();
    let (done, wait) = tokio::sync::oneshot::channel();
    let thread = std::thread::spawn(move || {
        let _guard = runtime.enter();
        test();
        let _ = done.send(());
    });
    let _ = wait.await;
    thread.join().unwrap();
}
