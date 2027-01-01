#[derive(Default)]
enum Token {
    #[default]
    Json,
    String,
    Escape,
    Picture,
    PictureEscape,
    Unicode(u8),
}

#[derive(Default)]
pub(crate) struct Compact {
    pub(crate) bytes: Vec<u8>,
    token: Token,
}

impl Compact {
    pub(crate) fn feed(&mut self, chunk: &[u8], limit: usize) -> bool {
        for &byte in chunk {
            if matches!(self.token, Token::PictureEscape) && byte == b'/' {
                self.bytes.pop();
                self.token = Token::Picture;
                continue;
            }
            if matches!(self.token, Token::Picture)
                && matches!(byte, b' '..=b'!' | b'#'..=b'[' | b']'..=b'~')
            {
                continue;
            }
            if self.bytes.len() >= limit {
                return false;
            }
            self.token = self.next(byte);
            self.bytes.push(byte);
        }
        true
    }

    fn next(&self, byte: u8) -> Token {
        use Token::{Escape, Json, Picture, PictureEscape, String, Unicode};
        match (&self.token, byte) {
            (Json, b'"') if self.picture_field() => Picture,
            (Json, b'"') | (Escape, _) => String,
            (String | Picture, b'"') | (Json, _) => Json,
            (String, b'\\') => Escape,
            (String, b'/') if self.array_image() => Picture,
            (String, _) => String,
            (Picture, b'\\') => PictureEscape,
            (PictureEscape, b'u') => Unicode(4),
            (Unicode(n), _) if *n > 1 => Unicode(n - 1),
            (Picture | PictureEscape | Unicode(_), _) => Picture,
        }
    }

    fn picture_field(&self) -> bool {
        let Some(prefix) = self.bytes.trim_ascii_end().strip_suffix(b":") else {
            return false;
        };
        let key = prefix.trim_ascii_end();
        key.ends_with(br#""data""#)
            || key.ends_with(br#""image_url""#)
            || key.ends_with(br#""file_data""#)
            || key.ends_with(br#""base64""#)
    }

    fn array_image(&self) -> bool {
        self.bytes
            .strip_suffix(br#""data:image"#)
            .is_some_and(|prefix| matches!(prefix.trim_ascii_end().last(), Some(b'[' | b',')))
    }
}

#[test]
fn escaped_words_cross_chunks_and_the_kept_bytes_have_a_limit() {
    let input =
        br#"{"text":"say \"data\":\"here\"","data" : "abc\/def","image_url":"ghi","text2":"end"}"#;
    let expected = br#"{"text":"say \"data\":\"here\"","data" : "","image_url":"","text2":"end"}"#;
    let mut compact = Compact::default();
    for byte in input {
        assert!(compact.feed(&[*byte], expected.len()));
    }
    assert_eq!(compact.bytes, expected);
    assert!(!compact.feed(b" ", expected.len()));
}
