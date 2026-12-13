//! Arena selection is local to setup. Only the resolved map and seed enter a match.
use cco_core::Map;
use std::{
    error::Error,
    ffi::OsString,
    time::{SystemTime, UNIX_EPOCH},
};

/// The built-in scenario, an editable document or a reproducible random map.
#[derive(Default)]
pub enum Arena {
    #[default]
    Basin,
    Document(Map, String),
    Random(u64),
}

impl Arena {
    /// Resolve file paths and the shared random:SEED selector before opening a lobby.
    pub fn load(path: OsString) -> Result<Self, Box<dyn Error>> {
        if let Some(value) = path.to_str().and_then(|s| s.strip_prefix("random:")) {
            return Ok(Self::Random(value.parse()?));
        }
        let name = short_name(std::path::Path::new(&path));
        let map = cco_core::landscape::MapFile::parse(&std::fs::read(path)?)?.into_battle()?;
        for p in 0..=1 {
            cco_ai::Analysis::scan(&map, p)?;
        }
        Ok(Self::Document(map, name))
    }

    /// The clock supplies only a short, shareable menu choice before tick zero.
    pub fn roll(&self) -> Self {
        let seed = u64::from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos(),
        );
        Self::Random(if matches!(self, Self::Random(old) if *old == seed) {
            seed + 1
        } else {
            seed
        })
    }

    /// Preserve the original gameplay seed for built-in and file-based matches.
    pub fn resolve(&self) -> (Map, u64) {
        match self {
            Self::Basin => (Map::basin(), 9),
            Self::Document(map, _) => (map.clone(), 9),
            Self::Random(seed) => (Map::arena(*seed), *seed),
        }
    }

    /// Show the exact random seed so that both players can select the same map.
    pub fn title(&self) -> String {
        match self {
            Self::Basin => "The Basin".into(),
            Self::Document(m, name) => {
                let [w, h] = m.dimensions();
                format!("{name}  {w} x {h}")
            }
            Self::Random(seed) => format!("Seed {seed}"),
        }
    }
}

/// Keep the sidebar title short even for a long user-selected path.
pub fn short_name(path: &std::path::Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(14)
        .collect()
}
