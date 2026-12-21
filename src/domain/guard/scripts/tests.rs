use super::{
    LIMIT, bounded,
    output::{render, unescape},
};
#[test]
fn heredoc_limits() {
    let marker = "m".repeat(256);
    let safe = format!("cat <<{marker}\nx\n");
    assert_eq!(bounded(&safe), safe);
    for op in ["<<", "<<-", "<< '", "<<\""] {
        let text = format!("cat {op}{marker}m\nx\n");
        assert_eq!(bounded(&text), "cat ");
    }
    let text = "cat <<EOF\n".repeat(70);
    assert_eq!(bounded(&text).matches("<<").count(), 64);
}
#[test]
fn echo_and_printf_escapes() {
    let input = r"\a\b\e\E\f\n\r\t\v\\\x41\u0042\U00000043\104\0";
    assert_eq!(
        unescape(input, false),
        "\x07\x08\x1b\x1b\x0c\n\r\t\x0b\\ABCD"
    );
    assert_eq!(unescape(r#"\'\"\?"#, true), "'\"?");
    assert_eq!(unescape(r#"\'\"\?"#, false), r#"\'\"\?"#);
}
#[test]
fn printf_bounds() {
    assert!(render(&"x".repeat(LIMIT), &[], true).1);
    assert_eq!(render("%%", &[], true), ("%".into(), true));
    assert_eq!(
        render("%2$s%1$s", &["a".into(), "b".into()], true).0,
        "baba"
    );
    let text = render(&"%1$s".repeat(10000), &["x".repeat(60000)], true).0;
    assert!(text.len() > LIMIT && text.len() <= 120_000);
}
#[test]
fn printf_flags_and_integer_formats() {
    let args = ["65", "0x2a", "9", "'A", "-1.0"].map(str::to_owned);
    assert_eq!(render("%d %X %o %u %i", &args, true).0, "65 2A 11 65 -1");
    let args = ["abc", "def", "ghi"].map(str::to_owned);
    assert_eq!(render("%-5.2s%4s%c", &args, true).0, "ab  defg");
    assert!(!render("%! %s", &args, true).1);
    assert!(!render("%s %!", &args, true).1);
}
