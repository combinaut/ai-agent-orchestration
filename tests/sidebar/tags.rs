use super::{UnixListener, Value, call, json, launch};
use std::path::Path;
use std::process::Child;

fn snapshot(root: &Path) -> Value {
    let mut data = json!({"workspaces":[{"workspace_id":"a","label":"lead"}],
        "panes":[{"workspace_id":"a","pane_id":"a:p1","terminal_id":"old-a","cwd":root,"tokens":{"role":"architect"}}]});
    for id in ["b", "c", "d", "e", "f"] {
        data["workspaces"]
            .as_array_mut()
            .unwrap()
            .push(json!({"workspace_id":id,"label":id,"tokens":{"owner":"a"}}));
        data["panes"].as_array_mut().unwrap().push(json!({"workspace_id":id,"pane_id":format!("{id}:p1"),"terminal_id":format!("old-{id}"),"cwd":root}));
    }
    data
}

fn restart(data: &mut Value, generation: &str) {
    for space in data["workspaces"].as_array_mut().unwrap() {
        space["tokens"] = json!({});
    }
    for pane in data["panes"].as_array_mut().unwrap() {
        pane["tokens"] = json!({});
        pane["terminal_id"] = json!(format!("{generation}-{}", pane["workspace_id"]));
    }
}

fn owners(listener: &UnixListener, ids: &[&str]) {
    for id in ids {
        let update = call(listener, "workspace.report_metadata", &json!({}));
        assert_eq!(update["workspace_id"], *id);
        assert_eq!(update["tokens"]["owner"], "a");
    }
}

#[test]
fn restores_explicit_tags_after_restart() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let mut data = snapshot(root);
    let apply = |data: &Value| -> Child {
        let child = launch(root, "apply");
        call(&listener, "session.snapshot", &json!({"snapshot":data}));
        call(&listener, "agent.view.set", &json!({}));
        child
    };
    assert!(apply(&data).wait().unwrap().success());
    restart(&mut data, "new");
    let mut child = apply(&data);
    let role = call(&listener, "pane.report_metadata", &json!({}));
    assert_eq!(role["tokens"]["role"], "architect");
    owners(&listener, &["b", "c", "d"]);
    assert!(child.wait().unwrap().success());
    data["panes"][0]["tokens"] = json!({"role":"architect"});
    for i in 1..4 {
        data["workspaces"][i]["tokens"] = json!({"owner":"a"});
    }
    let mut child = apply(&data);
    owners(&listener, &["e", "f"]);
    assert!(child.wait().unwrap().success());
    restart(&mut data, "reset");
    data["panes"][0]["cwd"] = json!(root.parent().unwrap());
    assert!(apply(&data).wait().unwrap().success());
}
