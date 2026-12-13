//! Browse offline documents only on request. The game never searches for
//! an original installation. Resolve just the chosen map before replacing setup.
use super::{Arena, Intent, Item};
use bevy::prelude::*;
use std::path::{Path, PathBuf};

const KEYS: [KeyCode; 8] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
];

pub(super) struct Catalog {
    files: Vec<PathBuf>,
    page: usize,
    message: String,
}

impl Catalog {
    /// Include custom maps and both folders written by the optional importer.
    pub(super) fn open(root: &Path) -> Self {
        let mut files = vec![];
        for name in ["", "singleplayer", "multiplayer"] {
            let Ok(entries) = root.join(name).read_dir() else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_file())
                    && path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
                    && !entry.file_name().eq_ignore_ascii_case("report.json")
                {
                    files.push(path);
                }
            }
        }
        files.sort();
        let message = if files.is_empty() {
            "No local maps. Add JSON files to local-maps."
        } else {
            "Select a map to preview its terrain."
        };
        Self {
            files,
            page: 0,
            message: message.into(),
        }
    }

    fn pages(&self) -> usize {
        self.files.len().div_ceil(KEYS.len()).max(1)
    }

    pub(super) fn turn(&mut self, next: bool) {
        let count = self.pages();
        self.page = (self.page + if next { 1 } else { count - 1 }) % count;
        self.message = "Select a map to preview its terrain.".into();
    }

    /// Keep a bad document isolated from the current setup and the other entries.
    pub(super) fn choose(&mut self, index: usize) -> Option<Arena> {
        let path = self.files.get(index)?;
        match Arena::load(path.as_os_str().to_owned()) {
            Ok(arena) => Some(arena),
            Err(error) => {
                warn!("Cannot load {}: {error}", path.display());
                self.message = "Cannot play this map. Check terrain and sites.".into();
                None
            }
        }
    }

    pub(super) fn rows(&self) -> Vec<Item> {
        let mut rows = vec![
            Item::label(
                format!("LOCAL MAPS    /    {} of {}", self.page + 1, self.pages()),
                20.,
                50.,
                Color::WHITE,
            ),
            Item::label(&self.message, 13., 46., Color::WHITE),
        ];
        let first = self.page * KEYS.len();
        for (i, (path, key)) in self.files[first..].iter().zip(KEYS).enumerate() {
            let folder = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .unwrap_or("local");
            rows.push(Item::button(
                format!(
                    "[{}]  {folder:<14} {}",
                    i + 1,
                    crate::arena::short_name(path)
                ),
                key,
                Intent::Select(first + i),
            ));
        }
        if self.pages() > 1 {
            rows.push(Item::button(
                "[PgUp]    Previous page",
                KeyCode::PageUp,
                Intent::Page(false),
            ));
            rows.push(Item::button(
                "[PgDn]    Next page",
                KeyCode::PageDown,
                Intent::Page(true),
            ));
        }
        rows.push(Item::button(
            "[Esc]     Back to setup",
            KeyCode::Escape,
            Intent::Maps,
        ));
        rows
    }
}
