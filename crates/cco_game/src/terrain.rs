//! Paint square map texels before the camera projects the plane. Material
//! transitions depend only on discovered neighbors. Radar colors stay fixed.
mod art;
mod detail;

use art::Art;
use bevy::prelude::{Image, Vec2, Vec3, vec2, vec3};
use cco_core::{Fog, Terrain, Tile, World, landscape::Surface::*};
use image::RgbaImage;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Material {
    Sand,
    Dirt,
    Rock,
    Cliff,
    Trees,
    Grass,
    Road,
    Swamp,
    Shallow,
    Water,
    Deep,
    Slope,
    Tunnel,
    Oil,
}

impl Material {
    const FILES: [(Self, &str); 14] = [
        (Self::Sand, "sand.png"),
        (Self::Dirt, "dirt.png"),
        (Self::Rock, "rock.png"),
        (Self::Cliff, "cliff.png"),
        (Self::Trees, "trees.png"),
        (Self::Grass, "grass.png"),
        (Self::Road, "road.png"),
        (Self::Swamp, "swamp.png"),
        (Self::Shallow, "shallow.png"),
        (Self::Water, "water.png"),
        (Self::Deep, "deep.png"),
        (Self::Slope, "slope.png"),
        (Self::Tunnel, "tunnel.png"),
        (Self::Oil, "oil.png"),
    ];

    /// Map both native tiles and detailed terrain to reusable art families.
    fn of(terrain: Terrain) -> Self {
        match terrain {
            Terrain::Sand => Self::Sand,
            Terrain::Rock => Self::Rock,
            Terrain::Oil => Self::Oil,
            Terrain::Water => Self::Water,
            Terrain::Surface(t) => match t {
                Open => Self::Sand,
                NoGo | Impassable => Self::Rock,
                MediumWater => Self::Water,
                NoBuild => Self::Dirt,
                Trees => Self::Trees,
                InfantryOnly => Self::Grass,
                Swamp => Self::Swamp,
                ShallowWater => Self::Shallow,
                DeepWater => Self::Deep,
                Underground => Self::Tunnel,
                CliffSouth | CliffNorth | CliffWest | CliffEast | CliffNorthWest
                | CliffNorthEast | CliffSouthWest | CliffSouthEast => Self::Cliff,
                DownhillSouth | DownhillNorth | DownhillWest | DownhillEast | DownhillNorthWest
                | DownhillNorthEast | DownhillSouthWest | DownhillSouthEast => Self::Slope,
                Road
                | DownhillRoadNorth
                | DownhillRoadEast
                | DownhillRoadSouth
                | DownhillRoadWest
                | DownhillRoadNorthEast
                | DownhillRoadNorthWest
                | DownhillRoadSouthEast
                | DownhillRoadSouthWest => Self::Road,
            },
        }
    }

    fn water(self) -> bool {
        matches!(self, Self::Water | Self::Shallow | Self::Deep)
    }
}

/// A brush is resolved once per tile, including the borrowed custom artwork.
#[derive(Clone, Copy)]
struct Brush<'a> {
    kind: Material,
    art: Option<&'a RgbaImage>,
}

impl Brush<'_> {
    /// Texture coordinates use the map origin, so moving the camera or
    /// revealing another cell cannot shift the pattern.
    fn overlay(self, base: Vec3, x: usize, y: usize) -> Vec3 {
        let Some(img) = self.art else { return base };
        let [r, g, b, a] = img
            .get_pixel(x as u32 % img.width(), y as u32 % img.height())
            .0;
        base.lerp(vec3(r as f32, g as f32, b as f32), a as f32 / 255.)
    }
}

/// N, E, S, W in map coordinates. A hidden or off-map neighbor continues
/// the current surface, so shorelines cannot disclose unexplored water.
struct Patch<'a> {
    center: Brush<'a>,
    sides: [Brush<'a>; 4],
}

impl Patch<'_> {
    /// Combine generated detail, optional artwork, and a narrow irregular
    /// transition along shared edges. Preserve the well marker over any art.
    fn sample(&self, x: usize, y: usize, pitch: usize) -> [u8; 3] {
        let p = (vec2(x as f32, y as f32) + Vec2::splat(0.5)) / pitch as f32;
        let uv = p.fract();
        let kind = self.center.kind;
        let grain = detail::hash(x as i32, y as i32) - 0.5;
        let rough = detail::noise(p * 6.) - 0.5;
        let mut color = self.center.overlay(self.fill(p, rough, grain), x, y);
        let mut nearest = 0.24;
        let mut edge = None;
        for (side, d) in self.sides.iter().zip([uv.y, 1. - uv.x, 1. - uv.y, uv.x]) {
            if side.kind != kind && d < nearest {
                nearest = d;
                edge = Some(*side);
            }
        }
        if let Some(side) = edge {
            let distance = nearest + rough * 0.095 + grain * 0.035;
            let other = side.overlay(side.kind.color(), x, y);
            if kind.water() != side.kind.water() {
                if kind.water() {
                    let foam = (1. - (distance - 0.055).abs() * 18.).max(0.);
                    color = color
                        .lerp(vec3(112., 194., 186.), (0.53 - distance * 2.7).max(0.))
                        .lerp(vec3(216., 227., 205.), foam * 0.7);
                } else {
                    color *= 1. - (0.26 - distance * 2.).max(0.);
                }
            }
            color = color.lerp(other, (0.46 - distance * 3.).clamp(0., 0.75));
        }
        if kind == Material::Oil {
            let r = (uv - Vec2::splat(0.5)).length();
            if (0.25..0.34).contains(&r) {
                color = vec3(238., 172., 59.) * (1.14 - uv.y * 0.3);
            } else if r < 0.25 {
                color = color.lerp(vec3(18., 26., 29.), 0.72);
            }
        }
        color.to_array().map(|v| v.round() as u8)
    }
}

/// Reused across frames. The Bevy image itself caches the shaded tiles.
pub(crate) struct Painter {
    art: Art,
}

impl Default for Painter {
    fn default() -> Self {
        Self {
            art: crate::assets::root()
                .map(|root| Art::load(&root.join("terrain")))
                .unwrap_or_default(),
        }
    }
}

impl Painter {
    /// Supply an empty previous mask for a new map. Each changed fog cell
    /// invalidates its own pixels and, on discovery, adjacent transitions.
    pub(crate) fn paint(&mut self, w: &World, img: &mut Image, me: u8, previous: &[Fog]) {
        let map = w.map().expect("mapped view");
        let [width, height] = map.dimensions();
        let pitch = (2048 / usize::from(width.max(height))).min(40);
        let stride = usize::from(width) * pitch;
        let rows = usize::from(height) * pitch;
        let resized = img.width() != stride as u32 || img.height() != rows as u32;
        if resized {
            *img = crate::field::texture(stride as u32, rows as u32);
        }
        self.art.prepare(pitch);
        let pixels = img.data.as_mut().unwrap().as_chunks_mut::<4>().0;
        let index = |t: Tile| usize::from(t.1) * usize::from(width) + usize::from(t.0);
        let brush = |t: Tile| {
            let kind = Material::of(map.terrain(t).unwrap());
            Brush {
                kind,
                art: self.art.get(kind),
            }
        };
        for y in 0..height {
            for x in 0..width {
                let t = Tile(x, y);
                let fog = w.fog(me, t);
                let neighbors = [
                    Tile(x, y.wrapping_sub(1)),
                    Tile(x + 1, y),
                    Tile(x, y + 1),
                    Tile(x.wrapping_sub(1), y),
                ];
                let known = |n: Tile| w.fog(me, n) != Fog::Unknown;
                if !resized
                    && previous.get(index(t)) == Some(&fog)
                    && (fog == Fog::Unknown
                        || neighbors.iter().all(|&n| {
                            n.0 >= width
                                || n.1 >= height
                                || known(n) == (previous[index(n)] != Fog::Unknown)
                        }))
                {
                    continue;
                }
                let patch = (fog != Fog::Unknown).then(|| {
                    let center = brush(t);
                    Patch {
                        center,
                        sides: neighbors.map(|n| if known(n) { brush(n) } else { center }),
                    }
                });
                let left = usize::from(x) * pitch;
                let top = usize::from(y) * pitch;
                for j in top..top + pitch {
                    for i in left..left + pitch {
                        let rgb = match &patch {
                            None => [9, 15, 23],
                            Some(p) if fog == Fog::Explored => p.sample(i, j, pitch).map(|c| c / 3),
                            Some(p) => p.sample(i, j, pitch),
                        };
                        pixels[j * stride + i][..3].copy_from_slice(&rgb);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
