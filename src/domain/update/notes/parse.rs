use super::{MAX_ENTRY_CHARS, ReleaseNotes, Section, clean_whitespace};
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

mod item;
mod links;
use item::ItemBuilder;

pub(crate) fn parse(body: &str) -> ReleaseNotes {
    let mut state = State::default();
    for event in Parser::new(body) {
        state.handle(event);
    }
    state.finish()
}

#[derive(Default)]
struct State {
    sections: Vec<Section>,
    pending_title: Option<String>,
    heading: Option<(HeadingLevel, String)>,
    item_depth: usize,
    in_paragraph: bool,
    link: Option<(String, String)>,
    item: ItemBuilder,
}

impl State {
    fn handle(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) | Event::Code(text) => self.text(&text),
            Event::SoftBreak | Event::HardBreak => self.line_break(),
            _ => (),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Heading { level, .. } => {
                self.flush_item();
                self.heading = Some((level, String::new()));
            }
            Tag::Item => {
                self.flush_item();
                self.item_depth += 1;
            }
            Tag::Paragraph if self.item_depth == 0 => self.in_paragraph = true,
            Tag::Strong if self.item_depth > 0 || self.in_paragraph => self.item.start_strong(),
            Tag::Link { dest_url, .. } => self.link = Some((dest_url.into_string(), String::new())),
            _ => (),
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(_) => self.finish_heading(),
            TagEnd::Item => {
                self.flush_item();
                self.item_depth = self.item_depth.saturating_sub(1);
            }
            TagEnd::Paragraph if self.item_depth > 0 => self.item.push_text(" "),
            TagEnd::Paragraph => {
                self.flush_item();
                self.in_paragraph = false;
            }
            TagEnd::Strong => self.item.end_strong(),
            TagEnd::Link => self.finish_link(),
            _ => (),
        }
    }

    fn text(&mut self, text: &str) {
        if let Some((_, buf)) = &mut self.link {
            buf.push_str(text);
        } else if let Some((_, buf)) = &mut self.heading {
            buf.push_str(text);
        } else if self.item_depth > 0 || self.in_paragraph {
            self.item.push_text(text);
        }
    }

    fn line_break(&mut self) {
        if let Some((_, buf)) = &mut self.link {
            buf.push(' ');
        } else if let Some((_, buf)) = &mut self.heading {
            buf.push(' ');
        } else if self.in_paragraph && self.item_depth == 0 {
            self.flush_item();
        } else if self.item_depth > 0 {
            self.item.push_text(" ");
        }
    }

    fn finish_heading(&mut self) {
        let Some((level, raw)) = self.heading.take() else {
            return;
        };
        let title: String = clean_whitespace(&raw)
            .chars()
            .take(MAX_ENTRY_CHARS)
            .collect();
        if title.is_empty()
            || (matches!(level, HeadingLevel::H1 | HeadingLevel::H2) && is_release_banner(&title))
        {
            return;
        }
        self.pending_title = Some(map_section_title(&title));
    }

    fn finish_link(&mut self) {
        let Some((dest, label)) = self.link.take() else {
            return;
        };
        if let Some((_, buf)) = &mut self.heading {
            buf.push_str(&label);
        } else if self.item_depth > 0 || self.in_paragraph {
            self.item.push_link(&dest, &label);
        }
    }

    fn flush_item(&mut self) {
        let Some(entry) = self.item.take() else {
            return;
        };
        if let Some(title) = self.pending_title.take() {
            self.sections.push(Section {
                title: Some(title),
                subtitle: None,
                items: vec![entry],
            });
            return;
        }
        if let Some(section) = self.sections.last_mut() {
            section.items.push(entry);
        } else {
            self.sections.push(Section {
                title: None,
                subtitle: None,
                items: vec![entry],
            });
        }
    }

    fn finish(mut self) -> ReleaseNotes {
        self.flush_item();
        ReleaseNotes {
            sections: self.sections,
        }
    }
}

fn map_section_title(title: &str) -> String {
    match title.to_ascii_lowercase().as_str() {
        "features" => "New".into(),
        "bug fixes" => "Fixed".into(),
        _ => title.to_owned(),
    }
}

fn is_release_banner(title: &str) -> bool {
    let rest = title
        .strip_prefix("Release ")
        .or_else(|| title.strip_prefix("release "))
        .unwrap_or(title)
        .trim_start_matches('v');
    let mut parts = rest.split(|c: char| !c.is_ascii_digit());
    matches!(
        (parts.next(), parts.next()),
        (Some(major), Some(minor)) if !major.is_empty() && !minor.is_empty()
    )
}
