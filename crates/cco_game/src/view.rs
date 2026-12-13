//! Camera, procedural terrain and ground-space interaction.
use bevy::{
    asset::RenderAssetUsages,
    camera::ScalingMode,
    input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine},
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        view::screenshot::{Screenshot, save_to_disk},
    },
};

/// Ground selection radius in tiles.
#[derive(Component)]
pub struct Footprint(pub f32);

/// Generate a repeatable mottled surface with subtle tile edges.
fn terrain() -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: 1024,
            height: 1024,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    let mut seed = 9u32;
    for (i, pixel) in image
        .data
        .as_mut()
        .unwrap()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (i % 1024, i / 1024);
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let edge = if x % 32 == 0 || y % 32 == 0 { 10 } else { 0 };
        let wave = ((x as f32 * 0.045).sin() + (y as f32 * 0.065).cos()) * 6.;
        let v = (105. + wave) as u8 + (seed >> 28) as u8 - edge;
        pixel[..3].copy_from_slice(&[v + 13, v, v - 21]);
    }
    image
}

/// Build a fixed-angle view looking toward the origin.
fn pose(center: Vec3, degrees: f32) -> Transform {
    let angle = degrees.to_radians();
    let horizontal = angle.cos() * std::f32::consts::FRAC_1_SQRT_2;
    Transform::from_translation(center + Vec3::new(horizontal, angle.sin(), horizontal) * 40.)
        .looking_at(center, Vec3::Y)
}

/// Light the shared 3D scene and map one tile to one world unit.
pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(32., 32.))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(images.add(terrain())),
            perceptual_roughness: 1.,
            ..default()
        })),
    ));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 18000.,
            ..default()
        },
        Transform::from_xyz(-4., 9., 5.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 10.,
            },
            ..OrthographicProjection::default_3d()
        }),
        pose(Vec3::ZERO, 30.),
    ));
}

/// Pan along screen axes, zoom with the wheel and compare elevations with I.
pub fn navigate(
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    keys: Res<ButtonInput<KeyCode>>,
    wheel: Res<AccumulatedMouseScroll>,
    lines: Res<MouseScrollPixelsPerLine>,
    time: Res<Time>,
    mut center: Local<Vec3>,
    mut iso: Local<bool>,
) {
    let (transform, projection) = &mut *camera;
    let Projection::Orthographic(p) = &mut **projection else {
        return;
    };
    p.scale = (p.scale * 0.86_f32.powf(wheel.to_lines(&lines).delta.y)).clamp(0.35, 2.);
    let axis = |a, b| (keys.pressed(a) as i32 - keys.pressed(b) as i32) as f32;
    let x = axis(KeyCode::KeyD, KeyCode::KeyA);
    let z = axis(KeyCode::KeyS, KeyCode::KeyW);
    *center += Vec3::new(x + z, 0., z - x).normalize_or_zero() * time.delta_secs() * 8. * p.scale;
    *center = center.clamp(Vec3::splat(-16.), Vec3::splat(16.));
    if keys.just_pressed(KeyCode::KeyI) {
        *iso = !*iso;
    }
    **transform = pose(*center, if *iso { 35.26439 } else { 30. });
}

/// Resolve the cursor ray against the ground before testing nearby footprints.
pub fn pick(
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    window: Single<&Window>,
    buttons: Res<ButtonInput<MouseButton>>,
    models: Query<(Entity, &Transform, &Footprint)>,
    mut selected: Local<Option<Entity>>,
    mut gizmos: Gizmos,
) {
    let (cam, transform) = *camera;
    if let Some(cursor) = window.cursor_position()
        && let Ok(ray) = cam.viewport_to_world(transform, cursor)
        && let Some(point) = ray.plane_intersection_point(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
        && point.x.abs().max(point.z.abs()) < 16.
    {
        let tile = point.floor().xz();
        gizmos.cube(
            Transform::from_xyz(tile.x + 0.5, 0.02, tile.y + 0.5)
                .with_scale(Vec3::new(1., 0.01, 1.)),
            Color::WHITE,
        );
        if buttons.just_pressed(MouseButton::Left) {
            *selected = models
                .iter()
                .filter(|(_, t, r)| t.translation.distance(point) <= r.0)
                .min_by(|(_, a, _), (_, b, _)| {
                    a.translation
                        .distance_squared(point)
                        .total_cmp(&b.translation.distance_squared(point))
                })
                .map(|(entity, ..)| entity);
        }
    }
    if let Some(id) = *selected
        && let Ok((_, t, r)) = models.get(id)
    {
        gizmos.circle(
            Isometry3d::new(
                t.translation + Vec3::Y * 0.05,
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            r.0,
            Color::srgb(0.4, 1., 0.25),
        );
    }
}

/// Save a comparison frame on request or during an unattended smoke test.
pub fn capture(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time<Real>>,
    mut total: Local<f32>,
) {
    *frames += 1;
    let smoke = std::env::var_os("CCO_SMOKE").is_some();
    if keys.just_pressed(KeyCode::F12) || (smoke && *frames == 150) {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk("target/scene.png"));
    }
    if smoke && *frames > 150 {
        *total += time.delta_secs();
    }
    if smoke && *frames == 300 {
        info!(
            "Mean frame time over 150 frames: {} ms",
            *total * 1000. / 150.
        );
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, RenderTargetInfo};

    /// A known tile center must survive projection, ray casting and flooring.
    #[test]
    fn tile_round_trip_after_pan_and_zoom() {
        for angle in [30., 35.26439] {
            let transform = GlobalTransform::from(pose(Vec3::new(-2., 0., 3.), angle));
            for scale in [0.35, 1., 2.] {
                let mut projection = OrthographicProjection {
                    scaling_mode: ScalingMode::FixedVertical {
                        viewport_height: 10.,
                    },
                    scale,
                    ..OrthographicProjection::default_3d()
                };
                projection.update(1600., 900.);
                let mut cam = Camera::default();
                cam.computed.target_info = Some(RenderTargetInfo {
                    physical_size: UVec2::new(1600, 900),
                    scale_factor: 1.,
                });
                cam.computed.clip_from_view = projection.get_clip_from_view();
                let point = Vec3::new(-1.5, 0., 2.5);
                let pixel = cam.world_to_viewport(&transform, point).unwrap();
                let ray = cam.viewport_to_world(&transform, pixel).unwrap();
                let hit = ray
                    .plane_intersection_point(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .unwrap();
                assert_eq!(hit.floor().xz(), Vec2::new(-2., 2.));
            }
        }
    }
}
