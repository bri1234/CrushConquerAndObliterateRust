//! Terrain shading and tactical display sourced from the local player's view.
use crate::{Match, controls::Controls};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use cco_core::{Fog, Terrain, Tile, World};

/// Minimap size and inset in logical pixels.
pub const RADAR: f32 = 168.;
pub const PAD: f32 = 18.;

#[derive(Component)]
pub struct Status;

/// Material texture for the horizontal plane.
#[derive(Resource)]
pub struct Ground(pub Handle<Image>);

/// Dynamic minimap texture.
#[derive(Resource)]
pub struct Radar(Handle<Image>);

/// Convert a tile center to the renderer's XZ plane.
pub fn position(t: Tile) -> Vec3 {
    Vec3::new(t.0 as f32 - 11.5, 0., t.1 as f32 - 11.5)
}

/// Pick a tile with a half-open boundary on each axis.
pub fn tile(point: Vec3, dimensions: [u8; 2]) -> Option<Tile> {
    let p = point.xz() + Vec2::splat(12.);
    (p.min_element() >= 0. && p.cmplt(Vec2::from_array(dimensions.map(f32::from))).all())
        .then_some(Tile(p.x as u8, p.y as u8))
}

/// Allocate a CPU-editable sRGB texture.
pub fn image(size: u32) -> Image {
    texture(size, size)
}

fn texture(width: u32, height: u32) -> Image {
    Image::new_fill(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Build the minimap frame, persistent help strip and box selection overlay.
pub fn hud(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let radar = images.add(image(192));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(PAD - 3.),
            bottom: px(PAD - 3.),
            width: px(RADAR + 6.),
            height: px(RADAR + 6.),
            border: UiRect::all(px(3)),
            ..default()
        },
        BorderColor::all(Color::srgb(0.17, 0.35, 0.39)),
        ImageNode::new(radar.clone()),
    ));
    commands.insert_resource(Radar(radar));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(15),
            top: px(15),
            padding: UiRect::axes(px(14), px(9)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.025, 0.055, 0.075, 0.92)),
        Status,
        Text::new(""),
        TextColor(Color::srgb(0.73, 0.94, 1.)),
        TextFont {
            font_size: FontSize::Px(14.),
            ..default()
        },
    ));
    commands.spawn((
        crate::controls::Marquee,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            border: UiRect::all(px(1)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.2, 0.9, 1., 0.12)),
        BorderColor::all(Color::srgb(0.4, 1., 1.)),
    ));
}

/// Color terrain once from the same explored mask used by both displays.
fn palette(w: &World, t: Tile, me: u8) -> [u8; 3] {
    let fog = w.fog(me, t);
    if fog == Fog::Unknown {
        return [9, 15, 23];
    }
    let rgb = terrain_color(w.map().unwrap().terrain(t).unwrap());
    if fog == Fog::Explored {
        rgb.map(|c| c / 3)
    } else {
        rgb
    }
}

/// Shared radar and ground colors before visibility shading.
fn terrain_color(terrain: Terrain) -> [u8; 3] {
    match terrain {
        Terrain::Sand => [136, 108, 76],
        Terrain::Surface(surface) => {
            crate::palette::color(surface, false).map(|v| (u16::from(v) * 3 / 4) as u8)
        }
        Terrain::Rock => [73, 63, 59],
        Terrain::Oil => [29, 43, 38],
        Terrain::Water => [33, 92, 114],
    }
}

/// Keep the same world origin when a different map is selected in setup.
#[derive(Component)]
pub struct LandscapePlane;

pub fn plane([w, h]: [u8; 2]) -> Transform {
    let (x, z) = (f32::from(w), f32::from(h));
    Transform::from_xyz(x * 0.5 - 12., 0., z * 0.5 - 12.).with_scale(Vec3::new(x, 1., z))
}

/// Use the same square viewport for drawing, outlining and pointer inversion.
pub struct Overview {
    span: f32,
    inset: Vec2,
    dimensions: Vec2,
}

impl Overview {
    pub fn new(dimensions: [u8; 2]) -> Self {
        let dimensions = Vec2::from_array(dimensions.map(f32::from));
        let span = dimensions.max_element();
        Self {
            span,
            inset: (Vec2::splat(span) - dimensions) * 0.5,
            dimensions,
        }
    }

    fn project(&self, point: Vec2) -> Vec2 {
        (point + self.inset) * (192. / self.span)
    }

    pub fn pick(&self, normalized: Vec2) -> Option<Tile> {
        let p = normalized * self.span - self.inset;
        (p.min_element() >= 0. && p.cmplt(self.dimensions).all())
            .then_some(Tile(p.x as u8, p.y as u8))
    }
}

/// Draw texture details in tile-local coordinates.
pub(crate) fn paint(w: &World, img: &mut Image, me: u8) {
    let [width, height] = w.map().unwrap().dimensions();
    // Bound the longest texture edge while preserving square texels.
    let pitch = (2048 / usize::from(width.max(height))).min(24);
    let stride = usize::from(width) * pitch;
    let rows = usize::from(height) * pitch;
    if img.width() != stride as u32 || img.height() != rows as u32 {
        *img = texture(stride as u32, rows as u32);
    }
    let pixels = img.data.as_mut().unwrap().as_chunks_mut::<4>().0;
    for y in 0..height {
        for x in 0..width {
            let t = Tile(x, y);
            let base = palette(w, t, me);
            let kind = w.map().unwrap().terrain(t).unwrap();
            let visible = w.fog(me, t) == Fog::Visible;
            for j in 0..pitch {
                for i in 0..pitch {
                    let at = (y as usize * pitch + j) * stride + x as usize * pitch + i;
                    let (i, j) = (i * 24 / pitch, j * 24 / pitch);
                    let mut rgb = base;
                    if visible {
                        let noise =
                            ((at as u32).wrapping_mul(2654435761).rotate_left(11) % 15) as i16 - 7;
                        let r = (i as i16 - 12).pow(2) + (j as i16 - 12).pow(2);
                        let shade = match kind {
                            Terrain::Water
                            | Terrain::Surface(
                                cco_core::landscape::Surface::DeepWater
                                | cco_core::landscape::Surface::ShallowWater
                                | cco_core::landscape::Surface::MediumWater,
                            ) => {
                                if (j * 3 + i / 4) % 21 < 3 {
                                    14
                                } else {
                                    0
                                }
                            }
                            Terrain::Rock => {
                                if r > 120 {
                                    -18
                                } else if i + j < 19 {
                                    32
                                } else if i + j > 28 {
                                    -10
                                } else {
                                    8
                                }
                            }
                            Terrain::Oil => {
                                if (42..80).contains(&r) {
                                    rgb = [210, 159, 44];
                                }
                                0
                            }
                            Terrain::Sand | Terrain::Surface(_) => {
                                if i == 0 || j == 0 {
                                    -9
                                } else {
                                    0
                                }
                            }
                        };
                        rgb = rgb.map(|v| (i16::from(v) + noise + shade).clamp(0, 255) as u8);
                    }
                    pixels[at][..3].copy_from_slice(&rgb);
                }
            }
        }
    }
}

/// Refresh terrain when visibility changes or the setup preview switches maps.
#[allow(clippy::too_many_arguments)]
pub fn refresh(
    game: Res<Match>,
    controls: Res<Controls>,
    ground: Res<Ground>,
    mut plane_transform: Single<&mut Transform, With<LandscapePlane>>,
    radar: Res<Radar>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Vec<Fog>>,
    mut terrain: Local<Option<cco_core::Map>>,
    mut label: Single<&mut Text, With<Status>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
) {
    let w = game.replay.world();
    let me = game.player();
    let dim = w.map().unwrap().dimensions();
    let fog: Vec<_> = (0..dim[1])
        .flat_map(|y| (0..dim[0]).map(move |x| w.fog(me, Tile(x, y))))
        .collect();
    let switched = terrain.is_none() || (w.tick() == 0 && terrain.as_ref() != w.map());
    if switched {
        *terrain = w.map().cloned();
        **plane_transform = plane(dim);
    }
    if fog != *last || switched {
        paint(w, &mut images.get_mut(&ground.0).unwrap(), me);
        *last = fog;
    }
    let status = if game.playback {
        format!("REPLAY   /   TICK {}", w.tick())
    } else if game
        .network
        .as_ref()
        .is_some_and(|link| link.session.waiting())
    {
        format!("NETWORK   /   TICK {}    Waiting for opponent...", w.tick())
    } else if game.network.is_some() {
        format!("NETWORK   /   TICK {}    WASD  Pan    RMB  Move", w.tick())
    } else if w.skirmish().is_some() {
        format!(
            "{}   /   {:02}:{:02}    WASD  Pan    RMB  Move",
            game.opponent.arena.title(),
            w.tick() / 300,
            w.tick() / 5 % 60
        )
    } else {
        format!(
            "{} SELECTED    /    [F] {:?}    /    Drag to select     Right click to move     WASD to pan",
            controls.selected.len(),
            controls.formation
        )
    };
    if label.0 != status {
        label.0 = status;
    }
    let mut img = images.get_mut(&radar.0).unwrap();
    let preview = game.phase == crate::Phase::Setup
        && !matches!(game.opponent.arena, crate::arena::Arena::Basin);
    draw_radar(w, &controls, &mut img, me, preview);
    if preview {
        return;
    }
    let (cam, transform) = *camera;
    outline(cam, transform, &mut img, Overview::new(dim));
}

/// Project the four viewport edges onto the radar. Clip samples outside the map.
fn outline(cam: &Camera, transform: &GlobalTransform, img: &mut Image, view: Overview) {
    let Some(size) = cam.logical_viewport_size() else {
        return;
    };
    let corners = [
        Vec2::ZERO,
        Vec2::new(size.x, 0.),
        size,
        Vec2::new(0., size.y),
    ];
    let projected = corners.map(|p| {
        cam.viewport_to_world(transform, p)
            .ok()
            .and_then(|ray| ray.plane_intersection_point(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y)))
            .map(|hit| view.project(hit.xz() + Vec2::splat(12.)))
    });
    let pixels = img.data.as_mut().unwrap().as_chunks_mut::<4>().0;
    for i in 0..4 {
        if let (Some(a), Some(b)) = (projected[i], projected[(i + 1) % 4]) {
            let count = a.distance(b).ceil().clamp(1., 2048.) as usize;
            for step in 0..count {
                let p = a.lerp(b, step as f32 / count as f32);
                if p.min_element() >= 0. && p.max_element() < 192. {
                    pixels[p.y as usize * 192 + p.x as usize] = [189, 232, 224, 255];
                }
            }
        }
    }
}

/// Rebuild the contact layer from current sight without retaining old dots.
fn draw_radar(w: &World, controls: &Controls, img: &mut Image, me: u8, preview: bool) {
    let pixels = img.data.as_mut().unwrap().as_chunks_mut::<4>().0;
    let dim = w.map().unwrap().dimensions();
    let view = Overview::new(dim);
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let normalized = Vec2::new((i % 192) as f32 + 0.5, (i / 192) as f32 + 0.5) / 192.;
        let Some(t) = view.pick(normalized) else {
            *pixel = [3, 8, 12, 255];
            continue;
        };
        let terrain = w.map().unwrap().terrain(t).unwrap();
        let color = if (preview || w.fog(me, t) == Fog::Visible) && terrain == Terrain::Oil {
            [255, 190, 49]
        } else if preview {
            terrain_color(terrain)
        } else {
            palette(w, t, me)
        };
        pixel[..3].copy_from_slice(&color);
    }
    let mut dot = |t: Tile, radius: usize, color: [u8; 3]| {
        let c = view.project(Vec2::new(f32::from(t.0) + 0.5, f32::from(t.1) + 0.5));
        let (cx, cy) = (c.x as usize, c.y as usize);
        let r = radius.min((72. / view.span) as usize + 1);
        for y in cy.saturating_sub(r)..=(cy + r).min(191) {
            for x in cx.saturating_sub(r)..=(cx + r).min(191) {
                pixels[y * 192 + x][..3].copy_from_slice(&color);
            }
        }
    };
    for base in w.map().unwrap().bases() {
        let half = base.size / 2;
        let t = Tile(base.at.0 + half, base.at.1 + half);
        if (preview || w.fog(me, t) == Fog::Visible)
            && w.skirmish()
                .is_none_or(|b| b.sides[base.owner as usize].hq > 0)
        {
            dot(
                t,
                3,
                if base.owner == 0 {
                    [30, 190, 255]
                } else {
                    [255, 65, 41]
                },
            );
        }
    }
    if preview {
        return;
    }
    if let Some(battle) = w.skirmish() {
        for p in 0..=1 {
            let side = &battle.sides[p as usize];
            let color = if p == 0 {
                [30, 190, 255]
            } else {
                [255, 65, 41]
            };
            for product in cco_core::Product::BUILDINGS {
                let Some((t, size)) = battle.foundation(p, product) else {
                    continue;
                };
                if side.built(product) && w.fog(me, t) == Fog::Visible {
                    dot(t, usize::from(size) + 1, color);
                }
            }
            if let Some(t) = battle.tanker(p)
                && w.fog(me, t) == Fog::Visible
            {
                dot(t, 2, color);
            }
        }
    }
    for u in w.contacts(me) {
        dot(
            u.at,
            3,
            if controls.selected.contains(&u.id) {
                [111, 255, 90]
            } else if u.owner != 0 {
                [255, 65, 41]
            } else {
                [41, 220, 255]
            },
        );
    }
    if let Some(t) = tile(controls.center, dim) {
        dot(t, 1, [255; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cco_core::Replay;
    #[test]
    fn preview_shows_both_start_sites_without_revealing_them_in_play() {
        let game = Replay::parse(include_bytes!("../../../fixtures/arena42.json")).unwrap();
        let mut radar = image(192);
        let Tile(x, y) = game.world().skirmish().unwrap().layout.home(1);
        let offset = ((y as usize * 8 + 4) * 192 + x as usize * 8 + 4) * 4;
        for (preview, rgb) in [(true, [255, 65, 41]), (false, [9, 15, 23])] {
            draw_radar(game.world(), &Controls::default(), &mut radar, 0, preview);
            assert_eq!(radar.data.as_ref().unwrap()[offset..offset + 3], rgb);
            assert_eq!(game.world().fog(0, Tile(x, y)), Fog::Unknown);
        }
    }

    #[test]
    fn radar_hides_unknown_and_previously_visible_enemies() {
        let mut game = Replay::parse(include_bytes!("../../../fixtures/crossing.json"))
            .unwrap()
            .into_live();
        let mut radar = image(192);
        let sample = |image: &Image, x: usize, y: usize| {
            let offset = ((y * 8 + 4) * 192 + x * 8 + 4) * 4;
            let data = image.data.as_ref().unwrap();
            [data[offset], data[offset + 1], data[offset + 2]]
        };
        draw_radar(game.world(), &Controls::default(), &mut radar, 0, false);
        assert_eq!(sample(&radar, 15, 11), [255, 65, 41]);
        assert_eq!(sample(&radar, 19, 15), [9, 15, 23]);
        game.move_group(&[1, 2, 3, 4], Tile(4, 5));
        for _ in 0..12 {
            game.step().unwrap();
        }
        draw_radar(game.world(), &Controls::default(), &mut radar, 0, false);
        assert_eq!(
            sample(&radar, 15, 11),
            palette(game.world(), Tile(15, 11), 0)
        );
    }

    #[test]
    fn rectangular_ground_and_overview_use_the_same_bounds() {
        for dim in [[38, 210], [255, 10], [64, 48]] {
            let [w, h] = dim;
            let map = cco_core::Map::rectangle(24, w, h).unwrap();
            let game = Replay::battlefield(map, 9).unwrap();
            let mut ground = image(1);
            paint(game.world(), &mut ground, 0);
            assert_eq!(
                ground.width() * u32::from(h),
                ground.height() * u32::from(w)
            );
            let view = Overview::new(dim);
            assert_eq!(view.pick(Vec2::ZERO), None);
            for t in [Tile(0, 0), Tile(w - 1, h - 1)] {
                assert_eq!(tile(position(t), dim), Some(t));
                let px = view.project(position(t).xz() + Vec2::splat(12.));
                assert_eq!(view.pick(px / 192.), Some(t));
            }
            assert_eq!(tile(position(Tile(w, h)), dim), None);
            draw_radar(
                game.world(),
                &Controls::default(),
                &mut image(192),
                0,
                false,
            );
        }
    }
}
