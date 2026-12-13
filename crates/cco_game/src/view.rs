//! Camera, procedural terrain and ground-space interaction.
use bevy::{
    camera::ScalingMode,
    input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};

use crate::{controls::Controls, field};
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
    let ground = images.add(field::image(576));
    commands.insert_resource(field::Ground(ground.clone()));
    commands.spawn((
        field::LandscapePlane,
        field::plane([cco_core::SIDE; 2]),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(1., 1.))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(ground),
            perceptual_roughness: 1.,
            reflectance: 0.,
            ..default()
        })),
    ));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: 18000.,
            ..default()
        },
        // At a fixed 40-tile eye distance the whole visible plane fits one
        // shadow cascade, even at 2x zoom and 30 degrees of elevation.
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 1,
            minimum_distance: 12.,
            maximum_distance: 64.,
            ..default()
        }
        .build(),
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
#[allow(clippy::too_many_arguments)]
pub fn navigate(
    game: Res<crate::Match>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    keys: Res<ButtonInput<KeyCode>>,
    wheel: Res<AccumulatedMouseScroll>,
    lines: Res<MouseScrollPixelsPerLine>,
    time: Res<Time>,
    real: Res<Time<Real>>,
    mut controls: ResMut<Controls>,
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
    let center = &mut controls.center;
    let delta = if game.playback {
        real.delta_secs()
    } else {
        time.delta_secs()
    };
    *center += Vec3::new(x + z, 0., z - x).normalize_or_zero() * delta * 8. * p.scale;
    let [w, h] = game
        .replay
        .world()
        .map()
        .unwrap()
        .dimensions()
        .map(f32::from);
    *center = center.clamp(Vec3::splat(-12.), Vec3::new(w - 12., 0., h - 12.));
    if keys.just_pressed(KeyCode::KeyI) {
        *iso = !*iso;
    }
    **transform = pose(*center, if *iso { 35.26439 } else { 30. });
}

/// Save a comparison frame on request or during an unattended smoke test.
#[allow(clippy::too_many_arguments)]
pub fn capture(
    mut commands: Commands,
    game: Res<crate::Match>,
    keys: Res<ButtonInput<KeyCode>>,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time<Real>>,
    mut total: Local<f32>,
    mut milestones: Local<(bool, u32)>,
) {
    *frames += 1;
    if keys.just_pressed(KeyCode::F12)
        && let Err(e) = std::fs::create_dir_all("target")
    {
        error!("Cannot create capture directory: {e}");
        return;
    }
    if let Some(link) = &game.network {
        if keys.just_pressed(KeyCode::F12)
            || (link.smoke && game.replay.world().tick() >= 85 && !milestones.0)
        {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(format!(
                    "target/{:?}.png",
                    link.session.report().role
                )));
            milestones.0 = true;
        }
        if link.smoke && link.archive.is_some() {
            exit.write(if link.session.report().complete {
                AppExit::Success
            } else {
                AppExit::error()
            });
        }
        return;
    }
    let mode = std::env::var_os("CCO_SMOKE");
    if mode.as_deref() == Some(std::ffi::OsStr::new("release")) {
        if game.replay.world().tick() == 85 {
            let path = if game.playback {
                "target/replay.png"
            } else {
                "target/live.png"
            };
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
        return;
    }
    let smoke = mode.is_some();
    if keys.just_pressed(KeyCode::F12) || (smoke && *frames == 150) {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk("target/scene.png"));
    }
    if smoke && *frames > 150 && *frames <= 300 {
        *total += time.delta_secs();
    }
    if smoke && *frames == 300 {
        info!(
            "Mean frame time over 150 frames: {} ms",
            *total * 1000. / 150.
        );
    }
    if smoke && game.playback && game.replay.world().skirmish().is_some() {
        let (tick, capture) = match mode.as_ref().and_then(|v| v.to_str()) {
            Some("defenses") => (186, "target/defenses.png"),
            Some("industry") => (216, "target/industry.png"),
            Some("roster") => (170, "target/roster.png"),
            Some("airlift") => (72, "target/airlift.png"),
            _ => (100, "target/basin.png"),
        };
        if game.replay.world().tick() >= tick && !milestones.0 {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(capture));
            milestones.0 = true;
        }
        if game.phase == crate::Phase::Results {
            milestones.1 += 1;
            if milestones.1 == 5 {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk("target/result.png"));
            }
            if milestones.1 < 90 {
                return;
            }
        }
    }
    if smoke && *frames >= 300 && (!game.playback || game.replay.finished()) {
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
