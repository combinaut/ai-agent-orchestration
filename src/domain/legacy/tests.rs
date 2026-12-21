use super::*;
#[test]
fn ordered_matches_and_bounds() {
    let rules=Rules::parse(r#"[{"kind":"A","paths":["**/*.{rb,js}"],"pattern":"(?i)x","exclude":["test/"]},{"kind":"B","paths":["**"]}]"#,"vendor/").unwrap().unwrap();
    assert!(rules.select("vendor/a.js").empty());
    assert_eq!(rules.select("test/a.js").classify("X"), Some("B"));
    let file = rules.select("a.rb");
    assert_eq!(file.classify("X"), Some("A"));
    assert_eq!(file.classify(&format!("{}X", "é".repeat(2000))), Some("B"));
    assert!(file.kinds(&b"x\0"[..]).unwrap().is_empty());
    assert_eq!(file.kinds(&b""[..]).unwrap(), BTreeSet::from(["B"]));
    assert_eq!(
        file.kinds(&b"x\nx\nb"[..]).unwrap(),
        BTreeSet::from(["A", "B"])
    );
}
#[test]
fn rejects_unbounded_rule_count() {
    let entries = vec![serde_json::json!({"kind":"X","paths":["**"]}); 65];
    assert!(Rules::parse(&Value::Array(entries).to_string(), "").is_err());
}

#[test]
fn glob_tokens_and_guards() {
    for (pattern, yes, no) in [
        ("a?b", "axb", "a/b"),
        ("a**b", "a/x/b", "a/x"),
        ("**/z", "z", "az"),
        ("{x,y}{a,b}", "yb", "yx"),
        ("x,y}", "x,y}", "x"),
        ("*.js", "a.js", "a/b.js"),
    ] {
        let glob = Globs::new([pattern].into_iter(), "paths").unwrap();
        assert!(glob.matches(yes));
        assert!(!glob.matches(no));
    }
    for p in ["{a", "{a,{b,c}}"] {
        assert_eq!(
            Globs::new([p].into_iter(), "paths").err(),
            Some(format!("paths: bad brace group in '{p}'"))
        );
    }
    for paths in [
        None,
        Some(serde_json::json!([])),
        Some(serde_json::json!([""])),
    ] {
        assert!(Globs::parse(paths.as_ref(), "paths").is_err());
    }
    assert!(Globs::parse(Some(&serde_json::json!([])), "exclude").is_ok());
}

#[test]
fn pattern_and_count_boundaries() {
    for pattern in ["", "a\0b"] {
        assert!(Rule::build("X", &serde_json::json!({"paths":["*"],"pattern":pattern})).is_err());
    }
    let entries = vec![serde_json::json!({"kind":"X","paths":["**"]}); 64];
    assert!(
        Rules::parse(&Value::Array(entries).to_string(), "")
            .unwrap()
            .is_some()
    );
}

#[test]
fn patchless_counts_both_sides() {
    let lines = "x\n".repeat(5000);
    assert!(diff::inserted("p", &lines, &lines).is_ok());
    let beyond = format!("{lines}x");
    assert!(diff::inserted("p", &beyond, &lines).is_err());
    assert!(diff::inserted("p", &lines, &beyond).is_err());
    let old = "x\n".repeat(500);
    let new = "y\n".repeat(500);
    assert_eq!(diff::inserted("p", &old, &new).unwrap().len(), 500);
    assert!(diff::inserted("p", &format!("{old}x"), &new).is_err());
}

#[test]
fn chunk_boundaries_preserve_utf8_and_binary_detection() {
    let rules = Rules::parse(r#"[{"kind":"X","pattern":"needle","paths":["**"]}]"#, "")
        .unwrap()
        .unwrap();
    let selection = rules.select("a");
    let mut data = format!("{}éneedle\n", "x".repeat(1024 * 1024 - 1)).into_bytes();
    assert!(selection.kinds(data.as_slice()).unwrap().is_empty());
    data.extend_from_slice(b"needle\n");
    assert_eq!(
        selection.kinds(data.as_slice()).unwrap(),
        BTreeSet::from(["X"])
    );
    for tail in [0, 0xff, 0xc2] {
        data.push(tail);
        assert!(selection.kinds(data.as_slice()).unwrap().is_empty());
        data.pop();
    }
}
