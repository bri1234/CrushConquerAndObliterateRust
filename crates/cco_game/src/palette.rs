//! Shared terrain colors for the editor, minimap and playable ground.
use cco_core::landscape::{Surface, Surface::*};

/// Temporary project colors. The second palette shows ground passability.
pub(crate) fn color(surface: Surface, access: bool) -> [u8; 3] {
    if access {
        return if surface.movement_mask() & 1 == 0 {
            [49, 56, 70]
        } else {
            [69, 178, 155]
        };
    }
    match surface {
        Open => [190, 158, 112],
        NoBuild => [149, 121, 90],
        NoGo => [76, 61, 55],
        Impassable => [51, 46, 48],
        Trees => [62, 104, 75],
        InfantryOnly => [130, 138, 88],
        Road => [236, 207, 144],
        Swamp => [79, 118, 102],
        ShallowWater => [82, 171, 182],
        MediumWater => [40, 119, 155],
        DeepWater => [27, 67, 108],
        Underground => [103, 83, 115],
        CliffSouth | CliffNorth | CliffWest | CliffEast | CliffNorthWest | CliffNorthEast
        | CliffSouthWest | CliffSouthEast => [95, 77, 69],
        DownhillSouth | DownhillNorth | DownhillWest | DownhillEast | DownhillNorthWest
        | DownhillNorthEast | DownhillSouthWest | DownhillSouthEast => [160, 107, 74],
        _ => [218, 168, 89],
    }
}
