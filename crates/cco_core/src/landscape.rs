//! Version 2 is a rectangular terrain document. It has no actors or duel rules.
//! Version 1 remains the wire format for existing scenarios and recordings.
use crate::{Map, Tile};
use serde::{Deserialize, Serialize};
use std::io::{Error, ErrorKind};

/// All terrain behavior is independent of the renderer's choice of artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Open,
    NoGo,
    NoBuild,
    Impassable,
    Trees,
    InfantryOnly,
    Road,
    Swamp,
    ShallowWater,
    MediumWater,
    DeepWater,
    CliffSouth,
    CliffNorth,
    CliffWest,
    CliffEast,
    CliffNorthWest,
    CliffNorthEast,
    CliffSouthWest,
    CliffSouthEast,
    DownhillSouth,
    DownhillNorth,
    DownhillWest,
    DownhillEast,
    DownhillNorthWest,
    DownhillNorthEast,
    DownhillSouthWest,
    DownhillSouthEast,
    DownhillRoadSouth,
    DownhillRoadNorth,
    DownhillRoadWest,
    DownhillRoadEast,
    DownhillRoadNorthWest,
    DownhillRoadNorthEast,
    DownhillRoadSouthWest,
    DownhillRoadSouthEast,
    Underground,
}

impl Surface {
    /// Match the C# terrain movement masks. Open ground accepts all three bits.
    pub fn movement_mask(self) -> u8 {
        use Surface::*;
        match self {
            Open => 7,
            Trees | InfantryOnly | Underground => 4,
            MediumWater => 6,
            DeepWater => 2,
            NoGo | Impassable | CliffSouth | CliffNorth | CliffWest | CliffEast
            | CliffNorthWest | CliffNorthEast | CliffSouthWest | CliffSouthEast => 0,
            _ => 1,
        }
    }

    /// Check a full foundation cell, independently of any unit occupying it.
    pub fn buildable(self) -> bool {
        use Surface::*;
        self.movement_mask() != 0
            && !matches!(
                self,
                NoBuild
                    | Trees
                    | InfantryOnly
                    | Swamp
                    | ShallowWater
                    | MediumWater
                    | DeepWater
                    | Underground
            )
    }
}

/// Neutral points of interest preserve their order and subcell precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Start,
    Oil,
}

/// Coordinates in 1/256 of a tile from the top left. No sprite offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub kind: Kind,
    pub at: [u32; 2],
}

/// Serialized representation kept private so a malformed document cannot
/// produce a landscape through unchecked deserialization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    version: u8,
    width: u8,
    height: u8,
    rows: Vec<Vec<Surface>>,
    landmarks: Vec<Landmark>,
}

/// A validated region with independent dimensions from 1 to 255 tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landscape(Data);

/// Report a document error before committing an edit or starting a conversion.
fn invalid(reason: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, reason)
}

impl Landscape {
    /// Construct a layout from complete, top-to-bottom rows.
    pub fn new(
        width: u8,
        height: u8,
        rows: Vec<Vec<Surface>>,
        landmarks: Vec<Landmark>,
    ) -> Result<Self, Error> {
        if width == 0
            || height == 0
            || rows.len() != usize::from(height)
            || rows.iter().any(|r| r.len() != usize::from(width))
        {
            return Err(invalid("invalid landscape dimensions"));
        }
        if landmarks
            .iter()
            .any(|m| m.at[0] >= u32::from(width) * 256 || m.at[1] >= u32::from(height) * 256)
        {
            return Err(invalid("landmark outside landscape"));
        }
        Ok(Self(Data {
            version: 2,
            width,
            height,
            rows,
            landmarks,
        }))
    }

    /// Validate both dimensions and landmarks on every load.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let data: Data = serde_json::from_slice(bytes)?;
        if data.version != 2 {
            return Err(invalid("expected a version 2 landscape"));
        }
        Self::new(data.width, data.height, data.rows, data.landmarks)
    }

    /// Portable, deterministic JSON containing only terrain and landmarks.
    pub fn document(&self) -> Vec<u8> {
        serde_json::to_vec(&self.0).expect("landscape is JSON data")
    }

    /// Width followed by height in grid cells.
    pub fn dimensions(&self) -> [u8; 2] {
        [self.0.width, self.0.height]
    }

    /// Source order is significant for multiplayer starting points.
    pub fn landmarks(&self) -> &[Landmark] {
        &self.0.landmarks
    }

    /// Read a cell without wrapping coordinates at the edge.
    pub fn surface(&self, Tile(x, y): Tile) -> Option<Surface> {
        self.0.rows.get(y as usize)?.get(x as usize).copied()
    }

    /// Change one terrain cell while preserving all landmarks.
    pub fn paint(&mut self, Tile(x, y): Tile, surface: Surface) -> Result<(), Error> {
        let cell = self
            .0
            .rows
            .get_mut(y as usize)
            .and_then(|row| row.get_mut(x as usize))
            .ok_or_else(|| invalid("outside landscape"))?;
        *cell = surface;
        Ok(())
    }

    /// Return the sizes of cardinally connected areas in descending order.
    /// This is a static terrain check. Landmarks do not impose collision rules.
    pub fn regions(&self, movement: u8) -> Vec<usize> {
        let [w, h] = self.dimensions().map(usize::from);
        let mut open: Vec<_> = self
            .0
            .rows
            .iter()
            .flatten()
            .map(|s| s.movement_mask() & movement != 0)
            .collect();
        let mut sizes = Vec::new();
        let mut stack = Vec::new();
        for start in 0..open.len() {
            if !std::mem::take(&mut open[start]) {
                continue;
            }
            stack.push(start);
            let mut count = 0;
            while let Some(i) = stack.pop() {
                count += 1;
                let mut visit = |n: usize| {
                    if std::mem::take(&mut open[n]) {
                        stack.push(n);
                    }
                };
                if i % w > 0 {
                    visit(i - 1);
                }
                if i % w + 1 < w {
                    visit(i + 1);
                }
                if i >= w {
                    visit(i - w);
                }
                if i + w < w * h {
                    visit(i + w);
                }
            }
            sizes.push(count);
        }
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        sizes
    }
}

/// Shared file dispatch for the editor and offline tools. A landscape
/// cannot be passed to the fixed-size v1 simulation by accident.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapFile {
    Battle(Map),
    Layout(Landscape),
}

impl MapFile {
    /// Reject ambiguous and unsupported versions before selecting a reader.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Header {
            version: u8,
        }
        match serde_json::from_slice::<Header>(bytes)?.version {
            1 => Map::parse(bytes)
                .map(Self::Battle)
                .map_err(|e| Error::new(ErrorKind::InvalidData, e)),
            2 => Landscape::parse(bytes).map(Self::Layout),
            _ => Err(invalid("unsupported map version")),
        }
    }

    /// Serialize in the original format, preserving the version.
    pub fn document(&self) -> Vec<u8> {
        match self {
            Self::Battle(m) => m.document(),
            Self::Layout(m) => m.document(),
        }
    }
}
