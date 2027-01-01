use super::clean;

#[test]
fn masks_after_flattening_and_keeps_readable_lines() {
    let raw = format!(
        "ok\n{}{}\x1b[31m{}\x1b[0m\nBearer sample\npassword=example\nhttps://example.org\u{202e}",
        "gh",
        "p_",
        "a".repeat(20)
    );
    assert_eq!(
        clean(&raw),
        "ok\n[hidden]\nBearer [hidden]\npassword=[hidden]\nhttps://example.org�"
    );
    assert_eq!(
        clean("\x1b]8;;https://example.org\x07words\x1b]8;;\x07"),
        "words"
    );
}

#[test]
fn credentials_keep_their_labels_and_surrounding_text() {
    for (input, expected) in [
        (
            "AWS_SECRET_ACCESS_KEY=sample ok",
            "AWS_SECRET_ACCESS_KEY=[hidden] ok",
        ),
        ("Cookie: session=sample; other=private", "Cookie: [hidden]"),
        ("Authorization: Basic sample", "Authorization: [hidden]"),
        ("/Users/person/src/file", "[hidden]/src/file"),
        ("mysql -psample", "mysql -p[hidden]"),
        ("--password=two\\ words end", "--password=[hidden] end"),
        (
            "AWS_SECRET_ACCESS_KEY=sample; echo done",
            "AWS_SECRET_ACCESS_KEY=[hidden]; echo done",
        ),
        ("SECRET_KEY=sample", "SECRET_KEY=[hidden]"),
        ("tests pass: sample", "tests pass: [hidden]"),
        ("PRIVATE_KEY='two words'", "PRIVATE_KEY=[hidden]"),
        (
            "postgres://user:pass@host/db",
            "postgres://[hidden]@host/db",
        ),
        ("https://user:pass@site", "https://[hidden]@site"),
        ("--password sample ok", "--password [hidden] ok"),
        ("--password=sample", "--password=[hidden]"),
        ("mysql -u root -psample db", "mysql -u root -p[hidden] db"),
        ("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhIn0.signature", "[hidden]"),
        ("a\r\nb", "a\nb"),
        (
            r#"{"client_secret":"sample"}"#,
            r#"{"client_secret":[hidden]}"#,
        ),
    ] {
        assert_eq!(clean(input), expected);
    }
}

#[test]
fn ordinary_commands_and_identifiers_stay_readable() {
    for text in [
        "git log c8bc6b96acb5266350e1482ef4d0701cd1dd5e30",
        "01941f29-7c00-7000-8000-000000000000",
        "src/private_key.rs",
        "https://example.org:8443/path",
        "mkdir -p dir",
        "log <task-notification>",
        "ssh -p 22",
        "ask user@example.org @ noon",
        "A password is required.",
    ] {
        assert_eq!(clean(text), text);
    }
}

#[test]
fn framework_secrets_keep_their_labels() {
    for name in [
        "SECRET_KEY_BASE",
        "RAILS_MASTER_KEY",
        "DB_PASS",
        "APP_DB_PASS",
    ] {
        assert_eq!(
            clean(&format!("{name}=example")),
            format!("{name}=[hidden]")
        );
    }
}

#[test]
fn quoted_values_span_lines() {
    assert_eq!(clean("password=\"a\nb\" end"), "password=[hidden] end");
    assert_eq!(clean("secret='a\nb' end"), "secret=[hidden] end");
}

#[test]
fn url_credentials_end_at_the_last_authority_separator() {
    assert_eq!(
        clean("https://u:x@y@host/p@th"),
        "https://[hidden]@host/p@th"
    );
    assert_eq!(clean("redis://:pass@host"), "redis://[hidden]@host");
}

#[test]
fn code_tokens_stay_readable() {
    for text in [
        "token: String",
        "token: String,",
        "tests pass: yes",
        "let token = next_token();",
        "password == other",
    ] {
        assert_eq!(clean(text), text);
    }
}

#[test]
fn code_exceptions_are_limited_to_code() {
    let call = "let token = fetch_value();";
    assert_eq!(clean(call), call);
    assert_eq!(clean("DB_PASS=next_token()"), "DB_PASS=[hidden]");
    assert_eq!(clean("password: String"), "password: [hidden]");
    assert_eq!(clean("export PASS=example"), "export PASS=[hidden]");
}
