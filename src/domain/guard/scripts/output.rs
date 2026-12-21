use super::{LIMIT, Stage};
use regex::Captures;

pub(in crate::domain::guard) fn printed(s: &Stage) -> Option<Vec<String>> {
    let args = s.args.get(1..)?;
    let raw = args.join(" ").replace("\\n", "\n");
    match s.name() {
        "echo" => {
            let first = args
                .iter()
                .position(|a| !pattern!(r"^-[neE]*$").is_match(a))
                .unwrap_or(args.len());
            let plain = args[first..].join(" ");
            let read = unescape(&plain, false);
            let bash = if args[..first].join("").ends_with('e') {
                read.clone()
            } else {
                plain.clone()
            };
            Some(vec![
                raw,
                bash,
                read,
                plain,
                unescape(&args.join(" "), false),
            ])
        }
        "printf" => Some(printf(args, raw)),
        _ => None,
    }
}
fn printf(mut args: &[String], raw: String) -> Vec<String> {
    while let Some(a) = args.first().filter(|a| matches!(a.as_str(), "--" | "-v")) {
        args = args
            .get(if a == "-v" { 2 } else { 1 }..)
            .unwrap_or_default();
    }
    let Some((format, args)) = args.split_first() else {
        return vec![raw];
    };
    let (text, ok) = render(format, args, true);
    let alt = if format.contains(['\'', '"', '?']) {
        render(format, args, false).0
    } else {
        text.clone()
    };
    let lines = if ok { raw.clone() } else { args.join("\n") };
    let joined = if ok { raw.clone() } else { args.join(" ") };
    vec![raw, text.clone(), alt, lines, text, joined]
}
pub(super) fn unescape(text: &str, quotes: bool) -> String {
    pattern!(
        r"(?s)\\(0[0-7]{0,3}|[1-7][0-7]{0,2}|x[\da-fA-F]{1,2}|u[\da-fA-F]{1,4}|U[\da-fA-F]{1,8}|.)"
    )
    .replace_all(text, |m: &Captures| escape(&m[1], quotes))
    .into_owned()
}
fn escape(s: &str, quotes: bool) -> String {
    let val = match s {
        "a" => 7,
        "b" => 8,
        "e" | "E" => 27,
        "f" => 12,
        "n" => 10,
        "r" => 13,
        "t" => 9,
        "v" => 11,
        "\\" => 92,
        "'" | "\"" | "?" if quotes => return s.into(),
        _ if s.starts_with(['x', 'u', 'U']) && s.len() > 1 => {
            u32::from_str_radix(&s[1..], 16).unwrap_or_default()
        }
        _ if s.starts_with(|c: char| c.is_ascii_digit()) => {
            u32::from_str_radix(s, 8).unwrap_or_default() % 256
        }
        _ => return format!("\\{s}"),
    };
    char::from_u32(val)
        .filter(|c| *c != '\0')
        .into_iter()
        .collect()
}
#[derive(Default)]
struct Format {
    used: usize,
    out: String,
    unknown: bool,
}
pub(super) fn render(format: &str, args: &[String], quotes: bool) -> (String, bool) {
    let mut state = Format::default();
    loop {
        let before = state.used;
        state.pass(format, args, quotes);
        if state.used >= args.len() || state.used <= before || state.out.len() > LIMIT {
            break;
        }
    }
    (state.out, !state.unknown)
}
impl Format {
    fn pass(&mut self, format: &str, args: &[String], quotes: bool) {
        let mut pos = 0;
        for m in pattern!(r"%(\d+\$)?([-+ #0']*)([1-9]\d*|\*)?(\.\*|\.\d*)?[hlLjtz]*([a-zA-Z%])")
            .captures_iter(format)
        {
            let Some(full) = m.get(0) else { continue };
            self.literal(&format[pos..full.start()], quotes);
            self.conversion(&m, args);
            pos = full.end();
            if self.out.len() > LIMIT {
                return;
            }
        }
        self.literal(&format[pos..], quotes);
    }
    fn literal(&mut self, text: &str, quotes: bool) {
        self.unknown |= text.contains('%');
        self.out.push_str(&unescape(text, quotes));
    }
    fn conversion(&mut self, m: &Captures, args: &[String]) {
        let get = |i: usize| m.get(i).map_or("", |v| v.as_str());
        let (place, flags, width, precision, code) = (get(1), get(2), get(3), get(4), get(5));
        if code == "%" {
            self.out.push('%');
            return;
        }
        self.unknown |= place.len() >= 10;
        if let Ok(n) = place.trim_end_matches('$').parse::<u32>() {
            self.used = n.saturating_sub(1) as usize;
        }
        let stars = usize::from(width == "*") + usize::from(precision == ".*");
        self.used += stars;
        let arg = args.get(self.used).map_or("", String::as_str);
        self.used += 1;
        self.unknown |= stars > 0;
        self.append_value(code, arg, flags, width, precision);
    }
    fn append_value(&mut self, code: &str, arg: &str, flags: &str, width: &str, precision: &str) {
        let mut value = match code {
            "b" => unescape(arg, false),
            "q" => shell_words::quote(arg).into_owned(),
            "c" => arg.chars().take(1).collect(),
            "d" | "i" | "u" | "x" | "X" | "o" => integer(arg, code),
            "s" => arg.into(),
            _ => {
                self.unknown = true;
                arg.into()
            }
        };

        if let Some(p) = precision.strip_prefix('.').and_then(|s| s.parse().ok()) {
            value = value.chars().take(p).collect();
        }
        let pad = !width.is_empty()
            && width != "*"
            && width.parse::<usize>().unwrap_or(usize::MAX) > value.len();
        if pad && !flags.contains('-') {
            self.out.push(' ');
        }
        self.out.push_str(&value);
        if pad && flags.contains('-') {
            self.out.push(' ');
        }
    }
}
fn integer(arg: &str, code: &str) -> String {
    let arg = arg.trim_start();
    let n = if arg.starts_with(['\'', '"']) {
        arg.chars().nth(1).map_or(0, |c| i64::from(u32::from(c)))
    } else if let Some(hex) = arg.trim_start_matches(['-', '+']).strip_prefix("0x") {
        let value = i64::from_str_radix(hex, 16).unwrap_or_default();
        if arg.starts_with('-') { -value } else { value }
    } else {
        arg.split('.')
            .next()
            .unwrap_or_default()
            .parse::<i64>()
            .unwrap_or_default()
    };
    match code {
        "x" => format!("{n:x}"),
        "X" => format!("{n:X}"),
        "o" => format!("{n:o}"),
        _ => n.to_string(),
    }
}
