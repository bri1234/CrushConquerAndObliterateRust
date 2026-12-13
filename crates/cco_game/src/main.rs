//! Isometric Series 9 rendering laboratory.
mod view;
use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};

/// Start the standalone renderer.
fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "CCO | Series 9".into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, (setup, view::setup))
        .add_systems(Update, (view::navigate, view::pick, view::capture))
        .run();
}

/// Visual overrides for a single model instance.
#[derive(Component)]
struct Model {
    paint: Handle<StandardMaterial>,
    animation: Option<(Handle<AnimationGraph>, AnimationNodeIndex)>,
}

/// Place two teams on opposite sides of the test field.
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    for (side, color) in [
        (-1., Color::srgb(0.02, 0.65, 1.)),
        (1., Color::srgb(1., 0.19, 0.04)),
    ] {
        let paint = materials.add(color);
        for (name, x, z, radius, animated) in [
            ("rechenzentrum", 4., 0., 2.3, false),
            ("windturbine", 1., -5., 1.9, true),
            ("ki_angriffsjaeger", 1., 3., 1., true),
            ("ki_angriffsjaeger_kantig", 3.5, 4., 1., true),
        ] {
            let path = format!("series9/{name}.glb");
            let animation = animated.then(|| {
                let (graph, index) = AnimationGraph::from_clip(
                    server.load(GltfAssetLabel::Animation(0).from_asset(path.clone())),
                );
                (graphs.add(graph), index)
            });
            commands
                .spawn((
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    Transform::from_xyz(x * side, 0., z * side).with_rotation(
                        Quat::from_rotation_y(if name == "windturbine" {
                            std::f32::consts::PI
                        } else {
                            0.
                        }),
                    ),
                    Model {
                        paint: paint.clone(),
                        animation,
                    },
                    view::Footprint(radius),
                ))
                .observe(configure);
        }
    }
}

/// Apply shared paint only to tagged primitives and loop each exported action.
fn configure(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    models: Query<&Model>,
    mut players: Query<&mut AnimationPlayer>,
    mut surfaces: Query<(&GltfMaterialName, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let Ok(model) = models.get(ready.entity) else {
        return;
    };
    let mut painted = 0;
    let mut playing = false;
    for entity in children.iter_descendants(ready.entity) {
        if let Ok((name, mut material)) = surfaces.get_mut(entity)
            && name.0 == "TeamColor"
        {
            material.0 = model.paint.clone();
            painted += 1;
        }
        if let Some((graph, index)) = &model.animation
            && let Ok(mut player) = players.get_mut(entity)
        {
            player.play(*index).repeat();
            commands
                .entity(entity)
                .insert(AnimationGraphHandle(graph.clone()));
            playing = true;
        }
    }
    info!("Model ready: {painted} painted surfaces, animation active: {playing}");
}
