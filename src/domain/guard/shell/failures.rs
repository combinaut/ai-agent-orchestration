use super::{TokenizerError as Error, failure, recover};

#[test]
fn unhandled_tokenizer_errors_deny() {
    for error in [
        Error::UnterminatedEscapeSequence,
        Error::UnterminatedAnsiCQuote(brush_parser::SourcePosition::default()),
        Error::UnterminatedExtendedGlob(brush_parser::SourcePosition::default()),
        Error::UnterminatedVariable,
        Error::FailedDecoding,
        Error::MissingHereTagForDocumentBody,
        Error::MissingHereTag(";".into()),
        Error::MissingHereTagAtEndOfInput,
        Error::ExpansionNestingTooDeep,
        Error::ReadError(std::io::Error::other("read failed")),
    ] {
        let message = error.to_string();
        assert!(
            failure(&recover("echo harmless", error).stages()).is_some(),
            "{message}"
        );
    }
}

#[test]
fn heredoc_expansion_limit() {
    let body = format!("{}kill -9 -1{}", "echo $(".repeat(33), ")".repeat(33));
    assert!(failure(&super::command(&format!("cat <<EOF\n{body}\nEOF"))).is_some());
    assert!(failure(&super::command(&format!("cat <<'EOF'\n{body}\nEOF"))).is_none());
}

#[test]
fn unreadable_words_deny() {
    for input in [
        r#"env -S "echo '""#,
        "env -S",
        "echo >",
        r#"alias a="echo '"; a"#,
        r#"echo "'" | xargs echo"#,
        "echo `echo '`",
    ] {
        assert!(failure(&super::command(input)).is_some(), "{input}");
    }
}

#[test]
fn failed_expansions_deny() {
    let mut stage = super::Stage::default();
    stage.word("$'unfinished");
    assert!(stage.parse_error.is_some());
    let mut nested = super::Stage::default();
    super::expression("$'unfinished", None, &mut nested);
    assert!(nested.parse_error.is_some());
}

#[test]
fn recovered_substitutions_are_checked() {
    for cmd in [
        "echo '$(date)",
        "echo 'text `date`",
        "echo é '${HOME}",
        r#"echo "\$(date)"#,
        "cat <<EOF\n\\$(date)",
        "cat 3<<EOF\n\\`date`",
        r#"echo "$(date)"#,
        r#"echo "`date`"#,
        r#"echo "${x:-$(date)}"#,
        r#"echo "$(date) more"#,
        "echo $(date) '",
        "echo $((1+",
    ] {
        assert!(failure(&super::command(cmd)).is_some(), "{cmd}");
    }
}

#[test]
fn completed_literals_do_not_block_repair() {
    for input in [
        "echo '$(date)'; cat <<-EOF\nhello",
        "echo '$(date)'; echo 'ok",
        "echo é 'hello",
        "echo \"hello",
    ] {
        assert!(failure(&super::command(input)).is_none(), "{input}");
    }
}

#[test]
fn process_substitutions_have_redirect_targets() {
    for cmd in ["cat <(echo x)", "cat < <(echo x)", "echo x > >(cat)"] {
        assert!(failure(&super::command(cmd)).is_none(), "{cmd}");
    }
    for cmd in ["cat < <", "echo > >", "echo > ; true"] {
        assert!(failure(&super::command(cmd)).is_some(), "{cmd}");
    }
}

#[test]
fn denial_status() {
    let error = crate::domain::guard::evaluate(
        &crate::domain::guard::tests::FIXTURE,
        "echo \\",
        std::path::Path::new("/"),
    )
    .unwrap_err();
    assert_eq!(error.exit_code(), 2);
}

#[test]
fn recovered_redirects_keep_both_readings() {
    let mut redirects = Vec::new();
    super::readings("printf &>log <<EOF\nplain text", |stages| {
        assert!(failure(&stages).is_none());
        redirects.extend(
            stages
                .into_iter()
                .flat_map(|stage| stage.redirects)
                .map(|(operator, _)| operator),
        );
        None::<()>
    });
    assert_eq!(redirects, ["&>", ">"]);
}
