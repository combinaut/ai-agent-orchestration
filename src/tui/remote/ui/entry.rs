use super::{Key, Ui, io, quit};

impl Ui {
    pub(crate) fn input(&mut self, title: &str, initial: &str) -> io::Result<String> {
        self.entry(title, "", initial, false)?.ok_or_else(quit)
    }

    pub(crate) fn entry(
        &mut self,
        title: &str,
        hint: &str,
        initial: &str,
        back: bool,
    ) -> io::Result<Option<String>> {
        let keys = if back {
            "Type to replace   Enter accept   Tab back   Esc cancel"
        } else {
            "Type to replace   Enter accept   Esc quit"
        };
        let mut value = initial.to_owned();
        let mut fresh = true;
        loop {
            let mut body = format!("› {value}▏");
            if !hint.is_empty() {
                body.push('\n');
                body.push_str(hint);
            }
            self.draw(title, &body, keys)?;
            match self.read_key()? {
                Some(Key::Esc) if back => return Ok(None),
                Some(Key::Esc) => return Err(quit()),
                Some(Key::Tab) if back => return Ok(None),
                Some(Key::Enter) => return Ok(Some(value)),
                Some(Key::Backspace) => {
                    value.pop();
                }
                Some(Key::Char(c)) if !c.is_control() && value.len() < 128 => {
                    value = append(value, fresh, c);
                }
                _ => continue,
            }
            fresh = false;
        }
    }
}

fn append(mut value: String, fresh: bool, c: char) -> String {
    if fresh {
        value.clear();
    }
    value.push(c);
    value
}
