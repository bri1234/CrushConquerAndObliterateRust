//! Translate gameplay attributes and explicit map markers only. Pixel data,
//! palettes, tile references, overlays and mission objects are never decoded.
use crate::container::{Section, invalid, unpack};
use cco_core::landscape::{Kind, Landmark, Landscape, Surface, Surface::*};
use std::{collections::BTreeSet, io};

/// Terrain attribute byte order in the first MAPD layer.
const ATTRIBUTES: [Surface; 36] = [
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
];

/// Width and height in cells followed by the row-major terrain attribute bytes.
fn terrain<'a>(map: &Section<'a>) -> io::Result<(u8, u8, &'a [u8])> {
    let header = map.start;
    if map.word(header)? == 0 || !(1..=10).contains(&map.word(header + 4)?) {
        return Err(invalid("invalid MAPD header"));
    }
    let layer = map.word(header + 8)?;
    if map.word(layer)? != 0x5343524c || map.word(layer + 4)? != 32 || map.word(layer + 8)? != 32 {
        return Err(invalid("expected a 32 by 32 terrain layer"));
    }
    let dimension = |at| -> io::Result<u8> {
        let value = map.word(layer + at)?;
        if !(1..=255).contains(&value) {
            return Err(invalid("terrain dimension outside 1..255"));
        }
        Ok(value as u8)
    };
    let (w, h) = (dimension(12)?, dimension(16)?);
    if map.word(layer + 20)? != usize::from(w) * 32 || map.word(layer + 24)? != usize::from(h) * 32
    {
        return Err(invalid("inconsistent terrain dimensions"));
    }
    let bytes = map.bytes(map.word(layer + 28)?, usize::from(w) * usize::from(h))?;
    Ok((w, h, bytes))
}

/// Traverse the CPLC linked list in source order. IDs 8 and 16 are explicit
/// starts and deposits. Other records describe actors or mission behavior.
fn markers(section: Section<'_>, width: u8, height: u8) -> io::Result<Vec<Landmark>> {
    let base = section.start;
    let size = section.word(base)?;
    if size < 16 {
        return Err(invalid("short CPLC header"));
    }
    section.bytes(base + 4, size)?;
    let end = base + 4 + size;
    let mut at = section.word(base + 4)?;
    let mut visited = BTreeSet::new();
    let mut markers = vec![];
    while at != 0 {
        if at < base + 20 || at > end || end - at < 52 || !visited.insert(at) {
            return Err(invalid("invalid or cyclic CPLC record"));
        }
        let kind = match section.word(at)? {
            8 => Some(Kind::Start),
            16 => Some(Kind::Oil),
            _ => None,
        };
        if let Some(kind) = kind {
            // Match the C# integer pixel position. Each 32-pixel tile has 256 subcells.
            let x = (section.word(at + 4)? as i32) >> 8;
            let y = (section.word(at + 8)? as i32) >> 8;
            if x < 0 || y < 0 || x >= i32::from(width) * 32 || y >= i32::from(height) * 32 {
                return Err(invalid(format!("{kind:?} outside map at pixel ({x},{y})")));
            }
            markers.push(Landmark {
                kind,
                at: [x as u32 * 8, y as u32 * 8],
            });
        }
        at = section.word(at + 16)?;
    }
    if visited
        .iter()
        .zip(visited.iter().skip(1))
        .any(|(a, b)| b - a < 52)
    {
        return Err(invalid("overlapping CPLC records"));
    }
    Ok(markers)
}

/// Decode one map. Never substitute arbitrary terrain for unknown attributes.
pub fn convert(file: &[u8]) -> io::Result<Landscape> {
    let body = unpack(file)?;
    let map = Section::find(&body, b"MAPD")?.ok_or_else(|| invalid("missing MAPD export 0"))?;
    let (width, height, bytes) = terrain(&map)?;
    let mut unknown = vec![];
    let mut rows = Vec::new();
    for (y, row) in bytes.chunks_exact(usize::from(width)).enumerate() {
        let mut cells = Vec::new();
        for (x, &id) in row.iter().enumerate() {
            if let Some(&surface) = ATTRIBUTES.get(usize::from(id)) {
                cells.push(surface);
            } else {
                unknown.push(format!("{id} at ({x},{y})"));
            }
        }
        rows.push(cells);
    }
    if !unknown.is_empty() {
        return Err(invalid(format!("unmapped terrain: {}", unknown.join(", "))));
    }
    let landmarks = match Section::find(&body, b"CPLC")? {
        Some(section) => markers(section, width, height)?,
        None => vec![],
    };
    Landscape::new(width, height, rows, landmarks)
}
