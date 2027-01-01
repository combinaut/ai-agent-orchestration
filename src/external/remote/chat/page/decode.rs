use super::{ChatPage, Record, Source};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) input: u64,
    output: usize,
    items: usize,
}

impl Limits {
    pub(super) fn for_read(earlier: bool) -> Self {
        if earlier {
            Self {
                input: 128 * 1024,
                output: 127 * 1024,
                items: 512,
            }
        } else {
            Self {
                input: 64 * 1024,
                output: 30 * 1024,
                items: 128,
            }
        }
    }

    pub(super) fn single(self, page: &mut ChatPage, row: Record) {
        let mut budget = self.output;
        self.prepend(page, row, &mut budget, &mut HashMap::new());
        page.items.reverse();
    }

    fn prepend(
        &self,
        page: &mut ChatPage,
        mut row: Record,
        budget: &mut usize,
        deliveries: &mut HashMap<u64, Vec<usize>>,
    ) -> bool {
        if row.items.is_empty() {
            return true;
        }
        let size = serde_json::to_vec(&row.items).map_or(self.output + 1, |v| v.len());
        if size > self.output || row.items.len() > self.items {
            row.items.clear();
            row.gap(super::large::TOO_LARGE);
            row.delivery = None;
            return self.prepend(page, row, budget, deliveries);
        }
        if row.items.len() == 1
            && let Some(key) = row.delivery
        {
            let matches = deliveries.entry(key).or_default();
            if !row.queued {
                matches.push(page.items.len());
            } else if let Some(index) = matches.pop() {
                page.items[index].id.clone_from(&row.items[0].id);
                return true;
            }
        }
        if size > *budget || page.items.len() + row.items.len() > self.items {
            return false;
        }
        *budget -= size;
        page.items.extend(row.items.into_iter().rev());
        true
    }
}

impl Source {
    pub(super) fn decode(
        &self,
        page: &mut ChatPage,
        bytes: &[u8],
        start: u64,
        end: u64,
        limits: Limits,
    ) {
        let mut budget = limits.output;
        let mut deliveries = HashMap::new();
        let mut offset = end;
        let mut records = 0;
        for line in bytes.split_inclusive(|b| *b == b'\n').rev() {
            offset -= line.len() as u64;
            if offset == start && start > 0 {
                page.before = Some(format!(
                    "{}:{}",
                    page.generation,
                    offset + line.len() as u64
                ));
                break;
            }
            if !line.ends_with(b"\n") {
                continue;
            }
            let mut row = Record::new(offset);
            row.home = self.home.clone();
            self.project(line, &mut row);
            records += 1;
            if records > 512 || !limits.prepend(page, row, &mut budget, &mut deliveries) {
                page.before = Some(format!(
                    "{}:{}",
                    page.generation,
                    offset + line.len() as u64
                ));
                break;
            }
        }
        page.items.reverse();
    }
}
