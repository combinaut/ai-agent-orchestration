#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Coordinator,
    Architect,
    Worker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AgentState {
    Working,
    Waiting,
    Error,
    Done,
    Idle,
    Unknown,
}

impl AgentState {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Waiting => "Waiting for answer",
            Self::Error => "Error",
            Self::Done => "Done",
            Self::Idle => "Idle",
            Self::Unknown => "Status unknown",
        }
    }

    pub(crate) fn dot_class(self) -> &'static str {
        match self {
            Self::Working => "g",
            Self::Waiting => "o",
            Self::Error => "d",
            Self::Done | Self::Idle | Self::Unknown => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AiFamily {
    Claude,
    Codex,
    Gemini,
    Pi,
    Cursor,
    Other(String),
    Unknown,
}

impl AiFamily {
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini",
            Self::Pi => "Pi",
            Self::Cursor => "Cursor",
            Self::Other(name) => name,
            Self::Unknown => "Unknown AI",
        }
    }

    pub(crate) fn css_class(&self) -> &'static str {
        match self {
            Self::Claude => "ai-claude",
            Self::Codex => "ai-codex",
            Self::Gemini => "ai-gemini",
            Self::Pi => "ai-pi",
            Self::Cursor | Self::Other(_) | Self::Unknown => "ai-other",
        }
    }
}
