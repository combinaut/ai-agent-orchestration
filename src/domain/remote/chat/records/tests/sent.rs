use super::*;

fn send(files: &[Value], failed: bool) -> Value {
    let mut row = Record::new(42);
    row.claude(&json!({"type":"user","sessionId":"s","message":{"content":[
        {"type":"tool_result","tool_use_id":"toolu","is_error":failed,"content":if failed {"denied"} else {"/private/path.png"}}
    ]},"toolUseResult":{"caption":"password=demo","display":"render","attachments":files}}),"s");
    json!(row.items)
}

fn picture() -> Value {
    json!({"path":"/private/path.png","size":53899,"isImage":true,"media_type":"image/png",
        "pathValidated":true,"file_uuid":"ignored","thumbnail":{"width":400,"height":170},
        "content_sha256":"a0bee193b88f50d88ce1c562b6d9ea8c9be628c32e7083895bec27e2fd491123",
        "image_width":1568,"image_height":668})
}

#[test]
fn sent_picture_exposes_only_clean_display_fields() {
    let rows = send(&[picture()], false);
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["kind"], "Files");
    assert_eq!(rows[0]["text"], "password=[hidden]");
    assert_eq!(
        rows[0]["files"],
        json!([{"name":"path.png","kind":"image/png","size":53899,"width":1568,"height":668,"show":true}])
    );
    assert!(!rows.to_string().contains("/private"));
}

#[test]
fn missing_hash_relative_path_and_unknown_kind_keep_their_names() {
    let rows = send(
        &[
            json!({"path":"/a.png","media_type":"image/png","size":8}),
            json!({"path":"dir/b.pdf","media_type":"application/pdf"}),
            json!({"path":"/c","extra":1}),
        ],
        false,
    );
    let files = &rows[0]["files"];
    assert_eq!(files[0]["show"], true);
    assert_eq!(files[1]["name"], "b.pdf");
    assert_eq!(files[1]["show"], false);
    assert_eq!(files[2]["show"], false);
}

#[test]
fn failed_delivery_keeps_error() {
    let rows = send(&[picture()], true);
    assert_eq!(rows[0]["kind"], "Output");
    assert_eq!(rows[0]["text"], "denied");
}

#[test]
fn file_limit_marks_only_omissions() {
    for n in [16, 17, 32] {
        let rows = send(&vec![picture(); n], false);
        assert_eq!(rows[0]["files"].as_array().unwrap().len(), 16);
        assert_eq!(rows[1]["text"] == "More files on the Mac", n > 16);
    }
}

#[test]
fn malformed_sibling_and_unvalidated_path_cannot_expose_delivery_text() {
    let rows = send(
        &[
            json!({"unknown":1}),
            json!({"path":"/private/secret=demo","media_type":"image/png","pathValidated":false}),
        ],
        false,
    );
    assert_eq!(rows[0]["files"][0]["name"], "secret=[hidden]");
    assert_eq!(rows[0]["files"][0]["show"], false);
    assert!(!rows.to_string().contains("/private"));
}
