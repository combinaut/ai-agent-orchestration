use super::*;
fn agents(h: &TempDir) -> Command {
    let stub = h.path().join("herdr");
    fs::write(&stub,r#"#!/bin/sh
case "$*" in
 "agent list") printf '%s\n' "$BODY" >&"$FD"; exit "$CODE";;
 "workspace list") echo '{"result":{"workspaces":[{"workspace_id":"w2","tokens":{"owner":"w1"}}]}}'; exit "$WS";;
esac
"#).unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = command(h, "orch-agents");
    cmd.env("HERDR_BIN_PATH", stub)
        .env("CODE", "0")
        .env("WS", "0")
        .env("FD", "1");
    cmd
}
#[test]
fn agent_rows() {
    let h = tempfile::tempdir().unwrap();
    let home = h.path().display();
    let mut cmd = agents(&h);
    cmd.env("BODY",serde_json::json!({"result":{"agents":[
        {"name":"arch","pane_id":"p1","agent":"claude","agent_status":"working","workspace_id":"w1","tokens":{"role":"architect","band":"noise"},"cwd":format!("{home}/repo")},
        {"pane_id":"p2","workspace_id":"w2","cwd":format!("{home}foo/x")}
    ]}}).to_string());
    let text = format!(
        "arch p1 claude working w1 owner=- role=architect ~/repo\n- p2 - - w2 owner=w1 role=- {home}foo/x\n"
    );
    assert_eq!(output(&mut cmd), text);
    assert_eq!(
        output(cmd.env("WS", "1")),
        text.replace("owner=w1", "owner=-")
    );
}
#[test]
fn agent_errors() {
    let h = tempfile::tempdir().unwrap();
    let mut cmd = agents(&h);
    for body in [
        "not json",
        "[]",
        r#"{"error":{"message":"m"}}"#,
        r#"{"result":{"items":[]}}"#,
        r#"{"result":[]}"#,
        r#"{"result":{"agents":["a"]}}"#,
        r#"{"result":{"agents":{}}}"#,
    ] {
        rejects(
            &cmd.env("BODY", body).output().unwrap(),
            "herdr agent list failed",
        );
    }
    cmd.env("CODE", "1");
    let json = r#"{"error":{"code":"x","message":"offline"}}"#;
    for (fd, body, message) in [
        ("1", json, "offline"),
        ("2", json, "offline"),
        ("2", "boom", "boom"),
    ] {
        let out = cmd.env("FD", fd).env("BODY", body).output().unwrap();
        rejects(&out, message);
        assert_eq!(
            out.stderr,
            format!("ERROR: herdr agent list failed: {message}\n").as_bytes()
        );
    }
}
