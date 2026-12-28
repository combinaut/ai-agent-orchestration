use super::Panel;
use crate::{
    domain::agents::SWATCHES,
    tui::{
        settings::{
            editor::pick::Picker,
            rows::{Item, entries},
        },
        widgets::picks::Choice,
    },
};
use crossterm::event::KeyCode as Key;
use ratatui::style::Color;

impl Panel {
    pub(in crate::tui::settings) fn picking(&self) -> bool {
        self.picker.is_some()
    }

    pub(super) fn open_picker(&mut self) {
        let Some(edits) = &self.edits else { return };
        let Some((id, _)) = edits.architects().nth(self.index) else {
            return;
        };
        let current = SWATCHES[edits.groups.band(id)].0;
        let choices = SWATCHES
            .into_iter()
            .map(|(name, hex)| {
                let mut choice = Choice::marked(name, name, name == current, false);
                choice.swatch = hex.parse().ok();
                choice
            })
            .collect();
        self.picker = Some(Picker::new(choices, current));
    }

    pub(in crate::tui::settings) fn pick_key(&mut self, key: Key) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        match key {
            Key::Up | Key::Down => picker.step(key),
            Key::Esc => self.picker = None,
            Key::Enter => self.confirm_colour(),
            _ => (),
        }
    }

    pub(in crate::tui::settings) fn click_colour(&mut self, index: usize) {
        if let Some(picker) = &mut self.picker {
            picker.index = index;
            self.confirm_colour();
        }
    }

    fn confirm_colour(&mut self) {
        let (Some(picker), Some(edits)) = (self.picker.take(), &mut self.edits) else {
            return;
        };
        let id = edits
            .architects()
            .nth(self.index)
            .map(|(id, _)| id.to_owned());
        if let Some(id) = id {
            edits.set_color(&id, picker.index);
        }
    }

    pub(super) fn picker_items(&self, preview: Item) -> Option<(Vec<Item>, usize)> {
        let picker = self.picker.as_ref()?;
        let mut rows = entries::picks("Architect colour", &picker.choices);
        rows.insert(1, preview);
        rows.insert(2, Item::heading(""));
        Some((rows, picker.index))
    }

    pub(super) fn preview_colour(&self) -> Option<Color> {
        let picker = self.picker.as_ref()?;
        picker.choices[picker.index].swatch
    }
}
