#[derive(Default)]
pub(crate) enum Name {
    #[default]
    Ask,
    Changed,
    Accepted,
}

#[derive(Default)]
pub(crate) struct Facts {
    pub(crate) installed: bool,
    pub(crate) signed_in: bool,
    pub(crate) phone: bool,
    pub(crate) name: Name,
    pub(crate) https: bool,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Step {
    Install,
    Login,
    Phone,
    Name,
    Forget,
    Https,
    Route,
}

impl Facts {
    pub(crate) fn next(&self) -> Step {
        match self {
            Self {
                installed: false, ..
            } => Step::Install,
            Self {
                signed_in: false, ..
            } => Step::Login,
            Self { phone: false, .. } => Step::Phone,
            Self {
                name: Name::Ask, ..
            } => Step::Name,
            Self {
                name: Name::Changed,
                ..
            } => Step::Forget,
            Self { https: false, .. } => Step::Https,
            _ => Step::Route,
        }
    }
}

pub(crate) fn valid_name(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests;
