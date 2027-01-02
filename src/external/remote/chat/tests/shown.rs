use super::*;
use crate::domain::remote::chat::sent::ChatShown;

#[test]
fn exact_line_and_item_only() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/a");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sid.jsonl");
    let row = json!({"type":"user","sessionId":"sid","timestamp":"2027-01-01T00:00:00.000Z","message":{"content":[
        {"type":"text","text":"hi"},{"type":"tool_result","tool_use_id":"call"}]},
        "toolUseResult":{"attachments":[{"path":"/a.png","size":1,"media_type":"image/png"}]}});
    for n in [128 * 1024, 128 * 1024 + 1, 256 * 1024] {
        let line = format!(" {row}{}\n", " ".repeat(n - row.to_string().len() - 2));
        fs::write(&path, line).unwrap();
        let stamp = src.read(None, None).unwrap().stamp.unwrap();
        let view = super::super::shown::Selection {
            source: src.clone(),
            stamp,
        };
        let request = ChatShown {
            lease: String::new(),
            epoch: 0,
            item: "0-1".into(),
            generation: format!("{:x}", stamp.generation),
            file: 0,
            large: false,
        };
        assert_eq!(
            view.picture(&request).is_some_and(|p| p.sent.is_some()),
            n == 128 * 1024
        );
        invalid(&view, request);
    }
}

fn invalid(view: &super::super::shown::Selection, mut request: ChatShown) {
    for item in ["1-1", "0-0", "0-2", "18446744073709551615-1"] {
        request.item = item.into();
        assert!(view.picture(&request).is_none());
    }
}
