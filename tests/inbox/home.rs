use super::*;

pub(super) struct Home(tempfile::TempDir);

impl Home {
    pub(super) fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(home.state())
            .unwrap();
        home
    }

    pub(super) fn state(&self) -> PathBuf {
        self.0.path().join(".orch/state/remote")
    }

    pub(super) fn seed(&self, words: &str) -> Connection {
        let path = self.state().join("log.db");
        let db = Connection::open(&path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        db.execute_batch(
            "PRAGMA user_version=2;
          CREATE TABLE events(time,event,device);
          CREATE TABLE messages(id,device,role,text,state,why,session,wakes,made,changed);
          CREATE TABLE wakes(digest,id,attempt);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO messages VALUES(?1,?1,7,?2,'waiting',NULL,?3,1,unixepoch(),unixepoch())",
            params![ID, words, SESSION],
        )
        .unwrap();
        let hash = Sha256::digest(prompt()["prompt"].as_str().unwrap().as_bytes());
        db.execute("INSERT INTO wakes VALUES(?1,?2,1)", (hash.as_slice(), ID))
            .unwrap();
        db
    }

    pub(super) fn command(&self) -> Command {
        let dir = self.0.path();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
        cmd.env_clear()
            .env("HOME", dir)
            .env("ORCH_HOME", dir.join(".orch"))
            .env("PATH", dir)
            .env("ORCH_WATCHERS_SERVICE", "0")
            .env("HERDR_SOCKET_PATH", dir.join("fake.sock"));
        cmd
    }

    pub(super) fn silent(&self, input: &Value) -> bool {
        self.hook(input).is_empty()
    }

    pub(super) fn hook(&self, input: &Value) -> String {
        let mut child = self
            .command()
            .arg("claude-event")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success() && result.stderr.is_empty());
        String::from_utf8(result.stdout).unwrap()
    }
}
