//! Rectangular terrain preview. The editor camera and colors never enter a map.
use bevy::prelude::*;
use cco_core::{
    Tile,
    landscape::{Kind, Landscape, Surface, Surface::*},
};

/// Common brushes. Middle click samples any of the 36 terrain types.
pub const BRUSHES: [Surface; 9] = [
    Open,
    Impassable,
    NoBuild,
    Trees,
    Road,
    Swamp,
    ShallowWater,
    MediumWater,
    DeepWater,
];

/// Square view in tile space, with letterboxing on the shorter axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub(super) origin: IVec2,
    pub(super) span: i32,
    pub access: bool,
}

impl View {
    /// Fit the whole document at equal horizontal and vertical scale.
    pub fn fit(dim: [u8; 2]) -> Self {
        let span = i32::from(dim[0].max(dim[1]));
        let mut view = Self {
            origin: IVec2::ZERO,
            span,
            access: false,
        };
        view.clamp(dim);
        view
    }

    /// Keep a small map centered and pan only where the view is clipped.
    fn clamp(&mut self, dim: [u8; 2]) {
        for (i, len) in dim.into_iter().enumerate() {
            let limit = i32::from(len) - self.span;
            self.origin[i] = if limit < 0 {
                i32::from(len) / 2 - self.span / 2
            } else {
                self.origin[i].clamp(0, limit)
            };
        }
    }

    /// Find a cell from a normalized pointer, excluding empty margins.
    pub fn tile(self, local: Vec2, dim: [u8; 2]) -> Option<Tile> {
        let p = self.origin + (local * self.span as f32).floor().as_ivec2();
        (p.x >= 0 && p.y >= 0 && p.x < i32::from(dim[0]) && p.y < i32::from(dim[1]))
            .then_some(Tile(p.x as u8, p.y as u8))
    }

    /// Zoom about the cursor. Arrow keys move by a quarter screen.
    pub fn navigate(&mut self, keys: &ButtonInput<KeyCode>, dim: [u8; 2], cursor: Option<Vec2>) {
        if keys.just_pressed(KeyCode::Home) {
            *self = Self::fit(dim);
        }
        if keys.just_pressed(KeyCode::KeyP) {
            self.access = !self.access;
        }
        let old = self.span;
        let max = i32::from(dim[0].max(dim[1]));
        if keys.just_pressed(KeyCode::Equal)
            || keys.just_pressed(KeyCode::NumpadAdd)
            || keys.just_pressed(KeyCode::PageUp)
        {
            self.span = (old / 2).max(10).min(max);
        }
        if keys.just_pressed(KeyCode::Minus)
            || keys.just_pressed(KeyCode::NumpadSubtract)
            || keys.just_pressed(KeyCode::PageDown)
        {
            self.span = (old * 2).min(max);
        }
        let anchor = cursor.unwrap_or(Vec2::splat(0.5));
        self.origin += (anchor * old as f32).floor().as_ivec2()
            - (anchor * self.span as f32).floor().as_ivec2();
        let delta = |a, b| i32::from(keys.just_pressed(a)) - i32::from(keys.just_pressed(b));
        self.origin += IVec2::new(
            delta(KeyCode::ArrowRight, KeyCode::ArrowLeft),
            delta(KeyCode::ArrowDown, KeyCode::ArrowUp),
        ) * (self.span / 4).max(1);
        self.clamp(dim);
    }
}

/// Temporary project colors. The second palette shows ground passability.
pub(super) fn color(surface: Surface, access: bool) -> [u8; 3] {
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

/// Draw terrain at an integral pixel pitch with subcell markers above it.
pub fn raster(map: &Landscape, view: View, hover: Option<Tile>, image: &mut Image) {
    let span = view.span as usize;
    let pitch = 768 / span;
    let side = span * pitch;
    if image.width() != side as u32 {
        *image = crate::field::image(side as u32);
    }
    let pixels = image.data.as_mut().unwrap().as_chunks_mut::<4>().0;
    pixels.fill([13, 26, 37, 255]);
    for y in 0..span {
        for x in 0..span {
            let at = view.origin + IVec2::new(x as i32, y as i32);
            if at.min_element() < 0 {
                continue;
            }
            let t = Tile(at.x as u8, at.y as u8);
            let Some(s) = map.surface(t) else {
                continue;
            };
            let [r, g, b] = color(s, view.access);
            for j in 0..pitch {
                let left = (y * pitch + j) * side + x * pitch;
                let row = &mut pixels[left..left + pitch];
                row.fill([r, g, b, 255]);
                if pitch >= 14 || hover == Some(t) {
                    let border = if hover == Some(t) {
                        [255; 4]
                    } else {
                        [r / 2, g / 2, b / 2, 255]
                    };
                    if j == 0 || (hover == Some(t) && j == pitch - 1) {
                        row.fill(border);
                    }
                    row[0] = border;
                    if hover == Some(t) {
                        row[pitch - 1] = border;
                    }
                }
            }
        }
    }
    for mark in map.landmarks() {
        let center = (IVec2::new(mark.at[0] as i32, mark.at[1] as i32) - view.origin * 256)
            * pitch as i32
            / 256;
        let radius = (pitch as i32 / 2).clamp(4, 12) + if mark.kind == Kind::Start { 3 } else { 0 };
        let rgb = match mark.kind {
            Kind::Oil => [255, 191, 44, 255],
            Kind::Start => [57, 240, 255, 255],
        };
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let p = center + IVec2::new(dx, dy);
                if p.min_element() < 0 || p.max_element() >= side as i32 {
                    continue;
                }
                let dist = if mark.kind == Kind::Start {
                    dx.abs() + dy.abs()
                } else {
                    dx.abs().max(dy.abs())
                };
                if dist <= radius {
                    pixels[p.y as usize * side + p.x as usize] = if dist == radius {
                        [21, 27, 34, 255]
                    } else {
                        rgb
                    };
                }
            }
        }
    }
}

/// Explain the cell under the pointer and the current visualization.
pub fn details(map: &Landscape, view: View, hover: Option<Tile>) -> String {
    let starts = map
        .landmarks()
        .iter()
        .filter(|l| l.kind == Kind::Start)
        .count();
    let oil = map.landmarks().len() - starts;
    let label = if view.access {
        "Ground access"
    } else {
        "Terrain"
    };
    let cell = hover.and_then(|t| map.surface(t)).map_or_else(
        || "Move over a cell to inspect it".to_owned(),
        |s| {
            format!(
                "{s:?}   mask {}   {}",
                s.movement_mask(),
                if s.buildable() {
                    "buildable"
                } else {
                    "no build"
                }
            )
        },
    );
    format!("{label}   /   {starts} starts   /   {oil} oil\n{cell}")
}
