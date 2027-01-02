use super::*;
use crate::domain::remote::message::ChatSend;
use serde_json::json;

const ID: &str = "aa887766-1111-4000-8000-111111111111";

#[test]
fn upload_header_sizes_and_names() {
    let mut h = HeaderMap::new();
    h.insert(
        "x-file-name",
        "%0D%2F%5C%E2%80%AE%E2%80%A8%E2%81%A6foo.HEIC"
            .parse()
            .unwrap(),
    );
    for (size, expected) in [
        (0, 422),
        (1, 200),
        (512 * MIB, 200),
        (512 * MIB + 1, 413),
        (1024 * MIB, 413),
    ] {
        h.insert("x-file-size", size.to_string().parse().unwrap());
        let result = metadata(&h).map_or_else(
            |e| e.as_u16(),
            |op| {
                assert!(matches!(op,Operation::Upload(n,s) if n=="foo.HEIC"&&s==size));
                200
            },
        );
        assert_eq!(result, expected);
    }
    h.insert("x-file-size", "2".parse().unwrap());
    for name in ["%", "%01", "%2F", "%GG", "%ff"] {
        h.insert("x-file-name", name.parse().unwrap());
        assert!(matches!(metadata(&h), Err(BAD)));
    }
    h.insert("x-file-name", "%C3%A9".repeat(128).parse().unwrap());
    assert!(matches!(metadata(&h),Ok(Operation::Upload(n,_)) if n.len()==128));
}

#[test]
fn upload_ids_are_ordered_and_unique() {
    let mut value = json!({"id":ID,"lease":"","text":"","again":false,"epoch":1,"files":[ID]});
    let valid = |v: &serde_json::Value| {
        serde_json::from_value::<ChatSend>(v.clone()).is_ok_and(|m| m.valid())
    };
    assert!(valid(&value));
    value["choice"] = json!({});
    assert!(!valid(&value));
    value.as_object_mut().unwrap().remove("choice");
    for files in [json!([]), json!([ID, ID]), json!([ID.to_uppercase()])] {
        value["files"] = files;
        assert!(!valid(&value));
    }
    let ids: Vec<_> = (0..8)
        .map(|n| format!("aa887766-1111-4000-8000-{n:012}"))
        .collect();
    for count in 1..=8 {
        value["files"] = json!(&ids[..count]);
        assert_eq!(valid(&value), count <= 4);
    }
}

#[test]
fn upload_checks_both_ids_and_operation() {
    let mut h = HeaderMap::new();
    let device = DeviceId::from_random([1; 16]);
    h.insert("x-operation", "check".parse().unwrap());
    for (draft, file) in [(ID, ID), ("bad", ID), (ID, "bad")] {
        h.insert("x-message-id", draft.parse().unwrap());
        h.insert("x-file-id", file.parse().unwrap());
        assert_eq!(parse(&h, device).is_ok(), draft == ID && file == ID);
    }
}

#[test]
fn upload_preview_reservation_falls_back_at_the_byte_limit() {
    let free = 8192 * MIB;
    for used in [4093, 4094, 4095, 4096] {
        let expected = match used {
            4093 => Some(true),
            4096 => None,
            _ => Some(false),
        };
        assert_eq!(
            crate::domain::remote::message::allowance(0, used * MIB, MIB, free, true),
            expected
        );
    }
}

#[test]
fn upload_keeps_the_last_extension() {
    let mut h = HeaderMap::new();
    h.insert("x-file-size", "2".parse().unwrap());
    for ext in ["docx", "xlsx", "md", "pdf", "csv", "txt"] {
        let name = format!("{}.{ext}", "%C3%A9".repeat(128));
        h.insert("x-file-name", name.parse().unwrap());
        let Operation::Upload(n, _) = metadata(&h).unwrap() else {
            panic!()
        };
        assert!(n.len() <= 128 && n.ends_with(&format!(".{ext}")));
        assert_eq!(crate::domain::remote::message::suffix(&n), ext);
    }
}
