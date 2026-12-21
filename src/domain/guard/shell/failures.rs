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
            failure(&recover("echo harmless", error)).is_some(),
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
