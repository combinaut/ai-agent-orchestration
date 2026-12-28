use super::*;

fn reply(args: &[&str], patchless: bool) -> Result<String> {
    let response = match args {
        ["pr", "view", "1", "-R", "o/r", "--json", _] => {
            r#"{"baseRefName":"a/b","headRefOid":"123"}"#
        }
        [
            "api",
            "-H",
            "Accept: application/vnd.github.raw+json",
            "repos/o/r/contents/.orchestration.toml?ref=a%2Fb",
        ] => "[[legacy.rules]]\nkind=\"OLD\"\npaths=[\"**\"]\n",
        ["pr", "diff", "1", "-R", "o/r"] if patchless => {
            return Err(Error::Invalid("too_large".into()));
        }
        ["pr", "diff", "1", "-R", "o/r"] => "diff --git a/a b/a\n+++ b/a\n@@ -1 +1 @@\n+hi\n",
        ["api", "--paginate", "repos/o/r/pulls/1/files?per_page=100"] if patchless => {
            r#"[{"filename":"a","status":"added","additions":1}]"#
        }
        ["api", "repos/o/r/contents/a?ref=123"] if patchless => {
            r#"{"encoding":"base64","size":3,"content":"aG\nkK"}"#
        }
        _ => panic!("unexpected GitHub request {args:?}"),
    };
    Ok(response.into())
}

#[test]
fn scan_normal_and_patchless() {
    for patchless in [false, true] {
        let result = scan_text(
            "o/r",
            "1",
            "10",
            &|args| reply(args, patchless),
            |label, text| {
                let values = crate::domain::settings::repo(label, text, false)?;
                Rules::parse(&values["ORCH_LEGACY_RULES"], "")
            },
        );
        assert_eq!(result.unwrap().as_bytes(), b"OLD    a: hi\n");
    }
}
