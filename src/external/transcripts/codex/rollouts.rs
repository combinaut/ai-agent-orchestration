use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

pub(super) fn paths(sessions: &Path) -> Vec<PathBuf> {
    let entries = WalkDir::new(sessions)
        .min_depth(1)
        .max_open(8)
        .follow_links(false)
        .follow_root_links(true)
        .into_iter()
        .filter_entry(visible)
        .filter_map(Result::ok);
    let mut directory_order = Vec::new();
    let mut paths = Vec::new();
    for (position, entry) in entries.enumerate() {
        directory_order.truncate(entry.depth() - 1);
        if entry.file_type().is_dir() {
            directory_order.push(Reverse(position));
        } else if is_rollout(&entry) {
            paths.push((directory_order.clone(), entry.into_path()));
        }
    }
    // Equal timestamps use parent directories first and sibling directories in reverse read order.
    paths.sort_by(|(left, _), (right, _)| left.cmp(right));
    paths.into_iter().map(|(_, path)| path).collect()
}

fn visible(entry: &DirEntry) -> bool {
    !entry.file_name().as_encoded_bytes().starts_with(b".")
}

fn is_rollout(entry: &DirEntry) -> bool {
    entry.file_type().is_file()
        && entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(b"rollout-")
        && entry.path().extension().is_some_and(|ext| ext == "jsonl")
}
