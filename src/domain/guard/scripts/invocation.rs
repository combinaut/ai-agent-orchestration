use super::Stage;
#[derive(Default)]
pub(super) struct Invocation<'a> {
    positional: usize,
    pub command: bool,
    pub stdin: bool,
    syntax: Syntax,
    pub operand: Option<&'a str>,
}
#[derive(Default, PartialEq, Clone, Copy)]
enum Syntax {
    #[default]
    Run,
    Check,
    Interactive,
}
impl Syntax {
    fn update(self, flag: &str, letters: &str) -> Self {
        match (self, flag.starts_with('-')) {
            (_, true) if letters.contains('i') => Self::Interactive,
            (Self::Interactive, _) => Self::Interactive,
            (_, true) if letters.contains('n') => Self::Check,
            (_, false) if letters.contains('n') => Self::Run,
            (state, _) => state,
        }
    }
}
impl<'a> Invocation<'a> {
    fn parse(s: &'a Stage) -> Self {
        let mut result = Self::default();
        let mut words = s.args.iter().skip(1).map(String::as_str).peekable();
        while let Some(flag) = words.next() {
            if matches!(flag, "--" | "-") {
                result.operand = words.next();
                break;
            }
            if !flag.starts_with(['-', '+']) || flag == "+" {
                result.operand = Some(flag);
                break;
            }
            let skip = result.flags(s.name(), flag, words.peek().copied());
            if skip > 0 {
                words.nth(skip - 1);
            }
        }
        result.positional = s.args.len() - words.len();
        result
    }
    fn reads_stdin(&self) -> bool {
        self.stdin || self.operand.is_none()
    }
    fn dynamic_program(&self, stage: &Stage) -> bool {
        if stage.xargs_prefix.is_some_and(|len| self.positional > len) {
            return true;
        }
        self.operand.is_none_or(|code| {
            super::shell::positional_command(code)
                || stage
                    .replacement
                    .as_ref()
                    .is_some_and(|marker| code.contains(marker))
        })
    }
    fn flags(&mut self, name: &str, flag: &str, next: Option<&str>) -> usize {
        let special = matches!(name, "ksh" | "zsh");
        if !special && matches!(flag, "--rcfile" | "--init-file" | "-rcfile" | "-init-file") {
            return 1;
        }
        if flag.starts_with("--")
            || !special
                && matches!(
                    flag,
                    "-login"
                        | "-noediting"
                        | "-noprofile"
                        | "-norc"
                        | "-posix"
                        | "-protected"
                        | "-restricted"
                        | "-verbose"
                )
        {
            return 0;
        }
        let mut letters = &flag[1..];
        let mut skip = letters.matches(['o', 'O']).count();
        if special {
            let (head, tail) = letters.split_once('o').unwrap_or((letters, ""));
            let optional = name == "ksh" && next.is_some_and(|v| v.starts_with(['-', '+']));
            skip = usize::from(letters.contains('o') && tail.is_empty() && !optional);
            letters = head;
        }
        self.command |= letters.contains('c');
        self.stdin |= letters.contains('s');
        let resumed = flag.starts_with('+') && flag.ends_with('o') && next == Some("noexec");
        let letters = if resumed { "n" } else { letters };
        self.syntax = self.syntax.update(flag, letters);
        skip
    }
}
pub(in crate::domain::guard) fn shell(name: &str) -> bool {
    matches!(
        name,
        "sh" | "bash" | "dash" | "ksh" | "zsh" | "fish" | "ash"
    )
}
impl Stage {
    pub(in crate::domain::guard) fn arguments(&self) -> Option<String> {
        let start = match self.name() {
            "source" | "." => 2 + usize::from(self.args.get(1)?.as_str() == "--"),
            name if shell(name) => {
                let inv = Invocation::parse(self);
                inv.operand?;
                inv.positional - usize::from(inv.stdin && !inv.command)
            }
            _ => self.interpreter_arguments().unwrap_or(1),
        };
        let args = self.args.get(start..)?;
        if args.is_empty() {
            return None;
        }
        let mut code = args.join(" ");
        if let Some(index) = args.iter().position(|arg| guarded_argument(arg))
            && index > 0
        {
            code.push('\n');
            code.push_str(&args[index..].join(" "));
        }
        Some(code)
    }

    pub(in crate::domain::guard) fn receives_code(&self) -> bool {
        match self.name() {
            "source" | "." => self.end == super::shell::End::Open,
            "parallel" => self.args.len() == 1,
            name if shell(name) => {
                let inv = Invocation::parse(self);
                inv.command
                    && (self.xargs && inv.dynamic_program(self)
                        || inv
                            .operand
                            .is_some_and(|cmd| shell(crate::domain::guard::base(cmd.trim()))))
            }
            _ => false,
        }
    }

    pub(in crate::domain::guard) fn opaque_program(&self) -> bool {
        let Some(code) = self.program() else {
            return false;
        };
        code.starts_with(['$', '`'])
            || (self.name() == "eval" || !self.subs.is_empty()) && code.contains(['$', '`'])
    }

    pub(in crate::domain::guard) fn program(&self) -> Option<String> {
        if self.name() == "eval" {
            return Some(self.args[1..].join(" "));
        }
        if !shell(self.name()) {
            return None;
        }
        let inv = Invocation::parse(self);
        if inv.command || self.name() == "ksh" && !inv.stdin && inv.operand.is_some() {
            return inv.operand.map(str::to_owned);
        }
        if inv.reads_stdin() {
            return self.doc.as_ref().map(|doc| doc.body.clone());
        }
        None
    }
    pub(in crate::domain::guard) fn input(&self) -> bool {
        if !shell(self.name()) {
            return false;
        }
        let inv = Invocation::parse(self);
        !inv.command && inv.syntax != Syntax::Check && inv.reads_stdin()
    }
    pub(in crate::domain::guard) fn script(&self) -> Option<(&str, bool)> {
        match self.name() {
            "source" | "." => Some((self.args.iter().skip(1).find(|a| *a != "--")?, false)),
            name if shell(name) => {
                let inv = Invocation::parse(self);
                (!inv.command && !inv.reads_stdin() && inv.syntax != Syntax::Check)
                    .then_some((inv.operand?, false))
            }
            _ => self
                .args
                .first()
                .filter(|a| a.contains('/'))
                .map(|a| (a.as_str(), true)),
        }
    }
}

fn guarded_argument(arg: &str) -> bool {
    use crate::domain::guard::{base, wrappers};
    let name = base(arg.split_whitespace().next().unwrap_or_default());
    name == "kill" || wrappers::guarded(name)
}
