use super::{Kind, Setting};
use crate::{
    domain::settings::{Error, PROVIDERS, Result, TIERS, value::separator},
    tui::widgets::{field, step},
};
use crossterm::event::{KeyCode as Key, KeyEvent};
use tui_input::Input;

pub(super) mod pick;

pub(super) enum Editor {
    Text(Input),
    Choice(&'static [&'static str], usize),
    List(Entries),
    Pick(pick::Picker),
}

pub(super) struct Entries {
    pub items: Vec<String>,
    pub index: usize,
    pub field: Option<Input>,
    pub choices: &'static [&'static str],
    sep: char,
}

pub(super) fn next_choice<T: PartialEq>(choices: &[T], value: &T) -> Option<usize> {
    let index = choices.iter().position(|item| item == value)?;
    Some((index + 1) % choices.len())
}

pub(super) fn choices(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Boolean => &["1", "0"],
        Kind::Effort => &["", "low", "medium", "high", "xhigh", "max"],
        _ => &[],
    }
}

pub(super) fn label(kind: Kind, value: &str) -> &str {
    match (kind, value) {
        (Kind::Boolean, "1") => "[x] on",
        (Kind::Boolean, "0") => "[ ] off",
        (_, "") => "empty",
        _ => value,
    }
}

impl Editor {
    pub(super) fn open(s: &Setting, value: &str) -> Self {
        if let Some(picker) = pick::Picker::open(s, value) {
            return Self::Pick(picker);
        }
        if let Some(sep) = separator(s.kind) {
            let choices = match s.kind {
                Kind::Providers => PROVIDERS,
                Kind::Tiers => TIERS,
                _ => &[],
            };
            let items = value
                .split(sep)
                .filter(|_| !value.is_empty())
                .map(String::from)
                .collect();
            return Self::List(Entries {
                items,
                index: 0,
                field: None,
                choices,
                sep,
            });
        }
        let options = choices(s.kind);
        if options.is_empty() {
            return Self::Text(value.into());
        }
        Self::Choice(
            options,
            options.iter().position(|&v| v == value).unwrap_or_default(),
        )
    }

    pub(super) fn key(&mut self, key: KeyEvent) -> Result<Option<String>> {
        match self {
            Self::Text(text) if key.code == Key::Enter => return Ok(Some(text.value().to_owned())),
            Self::Text(text) => field(text, key, 4096),
            Self::Choice(values, i) => match key.code {
                Key::Enter => return Ok(Some(values[*i].into())),
                Key::Left | Key::Up => *i = (*i + values.len() - 1) % values.len(),
                Key::Right | Key::Down | Key::Char(' ') => *i = (*i + 1) % values.len(),
                _ => (),
            },
            Self::List(entries) => return entries.key(key),
            Self::Pick(picker) if key.code == Key::Enter => {
                if let Some(value) = picker.selected() {
                    return Ok(Some(value));
                }
                *self = Self::Text(Input::default());
            }
            Self::Pick(picker) => picker.step(key.code),
        }
        Ok(None)
    }

    pub(super) fn footer(&self) -> &'static str {
        match self {
            Self::Choice(..) => "←→ change · Enter confirm · Esc cancel",
            Self::Pick(_) => "Enter pick · Esc cancel",
            Self::List(e) if e.field.is_none() => e.footer(),
            _ => "Enter confirm · Ctrl-U clear · Esc cancel",
        }
    }
}

impl Entries {
    fn footer(&self) -> &'static str {
        if !self.choices.is_empty() {
            return "Space tick · s confirm · Esc discard";
        }
        match self.items.len() {
            0 => "a add · s confirm · Esc discard",
            1 => "Enter edit · a add · x delete · s confirm · Esc discard",
            200.. => "Enter edit · x delete · J/K move · s confirm · Esc discard",
            _ => "Enter edit · a add · x delete · J/K move · s confirm · Esc discard",
        }
    }

    fn key(&mut self, key: KeyEvent) -> Result<Option<String>> {
        if self.field.is_some() {
            self.input(key)?;
            return Ok(None);
        }
        let len = if self.choices.is_empty() {
            self.items.len()
        } else {
            self.choices.len()
        };
        match key.code {
            Key::Char('s') => return Ok(Some(self.items.join(&self.sep.to_string()))),
            Key::Up | Key::Down => self.index = step(self.index, key.code, len),
            Key::Char(' ') if !self.choices.is_empty() => self.tick(),
            _ if self.choices.is_empty() => self.edit(key.code)?,
            _ => (),
        }
        Ok(None)
    }

    fn tick(&mut self) {
        let selected = self.choices[self.index];
        self.items = self
            .choices
            .iter()
            .filter(|&&v| self.items.iter().any(|s| s == v) != (v == selected))
            .map(|v| (*v).into())
            .collect();
    }

    fn edit(&mut self, key: Key) -> Result<()> {
        let len = self.items.len();
        match key {
            Key::Char('a') if len >= 200 => return Err(Error("List limit: 200".into())),
            Key::Char('a') => {
                self.index = len;
                self.field = Some(Input::default());
            }
            Key::Enter => self.field = self.items.get(self.index).cloned().map(Input::new),
            Key::Char('x') if len > 0 => {
                self.items.remove(self.index);
                self.index = self.index.min(len.saturating_sub(2));
            }
            Key::Char('K' | 'J') if len > 0 => {
                let next = step(self.index, key, len);
                self.items.swap(self.index, next);
                self.index = next;
            }
            _ => (),
        }
        Ok(())
    }

    fn input(&mut self, key: KeyEvent) -> Result<()> {
        let Some(text) = &mut self.field else {
            return Ok(());
        };
        if key.code != Key::Enter {
            field(text, key, 4096);
            return Ok(());
        }
        let text = text.value();
        if text.is_empty() || text.contains(self.sep) {
            return Err(Error(format!("Entry is empty or contains {}", self.sep)));
        }
        if self.index == self.items.len() {
            self.items.push(text.to_owned());
        } else {
            text.clone_into(&mut self.items[self.index]);
        }
        self.field = None;
        Ok(())
    }
}
