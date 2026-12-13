//! Original procedural surfaces. Noise is anchored in map space and does
//! not consume the simulation random stream.
use super::{Material, Patch};
use bevy::prelude::{Vec2, Vec3, vec2, vec3};

/// Stable lattice samples in [0, 1].
pub(super) fn hash(x: i32, y: i32) -> f32 {
    let n = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    ((n ^ (n >> 15)) & 65535) as f32 / 65535.
}

/// Smooth value noise in tile coordinates, also used to break up edges.
pub(super) fn noise(p: Vec2) -> f32 {
    let [x, y] = p.floor().as_ivec2().to_array();
    let f = p - p.floor();
    let f = f * f * (Vec2::splat(3.) - 2. * f);
    let row = |j| hash(x, j) * (1. - f.x) + hash(x + 1, j) * f.x;
    row(y) * (1. - f.y) + row(y + 1) * f.y
}

impl Material {
    /// RGB values prior to isometric lighting and fog.
    pub(super) fn color(self) -> Vec3 {
        use Material::*;
        match self {
            Sand => vec3(159., 124., 84.),
            Dirt => vec3(128., 92., 68.),
            Rock => vec3(89., 78., 71.),
            Cliff => vec3(108., 81., 65.),
            Grass => vec3(127., 133., 78.),
            Trees => vec3(54., 92., 60.),
            Road => vec3(195., 163., 115.),
            Swamp => vec3(74., 109., 88.),
            Shallow => vec3(71., 154., 162.),
            Water => vec3(31., 99., 125.),
            Deep => vec3(22., 59., 99.),
            Slope => vec3(177., 105., 67.),
            Tunnel => vec3(83., 63., 85.),
            Oil => vec3(49., 57., 48.),
        }
    }
}

/// A jittered cellular pattern with a lit upper facet and dark crevices.
fn outcrop(p: Vec2, trees: bool) -> f32 {
    let p = p * if trees { 2.5 } else { 2.1 };
    let cell = p.floor().as_ivec2();
    let mut nearest = 10.;
    let mut second = 10.;
    let mut normal = Vec2::ZERO;
    for y in cell.y - 1..=cell.y + 1 {
        for x in cell.x - 1..=cell.x + 1 {
            let d = p
                - vec2(x as f32, y as f32)
                - Vec2::splat(0.18)
                - 0.64 * vec2(hash(x, y), hash(y + 63, x));
            let r = d.length_squared();
            if r < nearest {
                second = nearest;
                nearest = r;
                normal = d;
            } else if r < second {
                second = r;
            }
        }
    }
    let light = -normal.dot(vec2(0.56, 0.83));
    if trees {
        let leaves = noise(p * 4.5) - 0.5;
        let canopy = light * 0.55 + 0.18 - nearest * 1.38;
        canopy + leaves * 0.53 + (noise(p * 0.75) - 0.5) * 0.48
    } else {
        let face = (light * 4.).round() * 0.13;
        face + (second - nearest).min(0.19) * 2.4 - 0.34
    }
}

impl Patch<'_> {
    /// Extend two wheel tracks to connecting roads. An isolated road cell
    /// keeps a short pair of parallel marks along the east-west axis.
    fn tracks(&self, uv: Vec2) -> f32 {
        let [n, e, s, w] = self.sides.map(|v| v.kind == Material::Road);
        // On wide roads prefer the continuous axis over a short spur.
        let horizontal = (e && w) || (!(n && s) && (e || w || !(n || s)));
        let vertical = (n && s) || (!(e && w) && (n || s));
        let groove = |x: f32| (1. - ((x - 0.5).abs() - 0.21).abs() * 16.).max(0.);
        let h = if horizontal { groove(uv.y) } else { 0. };
        let v = if vertical { groove(uv.x) } else { 0. };
        h.max(v)
    }

    /// Slightly different frequency bands keep ground detail legible under units.
    pub(super) fn fill(&self, p: Vec2, rough: f32, grain: f32) -> Vec3 {
        use Material::*;
        let kind = self.center.kind;
        let low = noise(p * 0.74) - 0.5;
        let shade = match kind {
            Sand | Dirt | Grass => {
                let dune = (p.y * 9. + p.x * 3. + low * 5. + rough * 0.45).sin();
                low * 0.26 + rough * 0.11 + grain * 0.105 + dune * 0.033
            }
            Water | Deep | Shallow | Swamp => {
                let ripple = (p.y * 32. + p.x * 4. + low * 10. + rough * 2.8).sin();
                low * 0.3 + rough * 0.12 + grain * 0.04 + (ripple - 0.68).max(0.) * 0.55
            }
            Rock | Cliff | Trees | Tunnel => {
                outcrop(p + Vec2::splat(rough * 0.043), kind == Trees) + low * 0.27 + grain * 0.19
            }
            Road => low * 0.12 + rough * 0.08 + grain * 0.11 - self.tracks(p.fract()) * 0.16,
            Slope => low * 0.15 + grain * 0.12 + (p.x * 10. + p.y * 15. + rough).sin() * 0.12,
            Oil => grain * 0.24 + rough * 0.33,
        };
        kind.color() * (1. + shade)
    }
}
