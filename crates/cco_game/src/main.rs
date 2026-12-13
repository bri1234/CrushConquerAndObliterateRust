//! Interactive Series 9 battlefield and deterministic recording playback.
mod controls;
mod field;
mod view;
use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};
use cco_core::{Contact, Fog, Replay, Tile};

/// Run a live match, or open a navigation recording passed on the command line.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let (replay, playback) = match args.next() {
        None => (
            Replay::parse(include_bytes!("../../../fixtures/crossing.json"))?.into_live(),
            false,
        ),
        Some(flag) if flag == "--seed" => {
            let seed = args
                .next()
                .and_then(|s| s.to_str()?.parse().ok())
                .ok_or("expected an unsigned seed")?;
            (
                Replay::battlefield(cco_core::Map::generate(seed), seed)?,
                false,
            )
        }
        Some(flag) if flag == "--map" => {
            let path = args.next().ok_or("expected a map path")?;
            (
                Replay::battlefield(cco_core::Map::parse(&std::fs::read(path)?)?, 9)?,
                false,
            )
        }
        Some(path) => (Replay::parse(&std::fs::read(path)?)?, true),
    };
    if args.next().is_some() {
        return Err("unexpected arguments".into());
    }
    if replay.world().map().is_none() {
        return Err("expected a navigation recording".into());
    }
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.026, 0.043, 0.065)));
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "CCO | Series 9".into(),
            ..default()
        }),
        ..default()
    }))
    .insert_resource(Time::<Fixed>::from_hz(5.))
    .insert_resource(Match {
        replay,
        playback,
        previous: vec![],
    })
    .init_resource::<controls::Controls>()
    .add_systems(Startup, (setup, view::setup, field::hud))
    .add_systems(FixedUpdate, simulate)
    .add_systems(
        Update,
        (
            sync,
            controls::input,
            view::navigate,
            field::refresh,
            view::capture,
        )
            .chain(),
    );
    app.run();
    Ok(())
}

/// Simulation and a single presentation sample for interpolation.
#[derive(Resource)]
struct Match {
    replay: Replay,
    playback: bool,
    previous: Vec<Contact>,
}

/// Advance exactly one logical tick, independent of render frequency.
fn simulate(mut game: ResMut<Match>) {
    game.previous = game.replay.world().contacts(0).collect();
    if let Some(events) = game.replay.step()
        && game.playback
    {
        println!(
            "{} {:016x} {:?}",
            game.replay.world().tick(),
            game.replay.state_hash(),
            events
        );
    }
}

/// A stable reference to a model or static base center.
#[derive(Component)]
enum Actor {
    Scout(u32),
    Base(Tile),
}

/// Keep the root hidden unless current sight permits drawing its model and shadow.
fn sync(
    game: Res<Match>,
    clock: Res<Time<Fixed>>,
    mut models: Query<(&Actor, &mut Transform, &mut Visibility)>,
) {
    let world = game.replay.world();
    for (actor, mut transform, mut visibility) in &mut models {
        *visibility = Visibility::Hidden;
        match *actor {
            Actor::Base(t) if world.fog(0, t) == Fog::Visible => {
                *visibility = Visibility::Inherited
            }
            Actor::Scout(id) => {
                let Some(contact) = world.contacts(0).find(|u| u.id == id) else {
                    continue;
                };
                let to = field::position(contact.at);
                let from = game
                    .previous
                    .iter()
                    .find(|u| u.id == id)
                    .map_or(to, |u| field::position(u.at));
                transform.translation = from.lerp(to, clock.overstep_fraction());
                if from != to {
                    transform.look_to(to - from, Vec3::Y);
                }
                *visibility = Visibility::Inherited;
            }
            _ => {}
        }
    }
}

/// Visual overrides for a single model instance.
#[derive(Component)]
struct Model {
    paint: Handle<StandardMaterial>,
    animation: Option<(Handle<AnimationGraph>, AnimationNodeIndex)>,
}

/// Spawn all roots hidden until the first visibility update.
fn setup(
    mut commands: Commands,
    game: Res<Match>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let map = game.replay.world().map().unwrap();
    let paints = [Color::srgb(0.01, 0.65, 1.), Color::srgb(1., 0.12, 0.025)]
        .map(|color| materials.add(color));
    let path = "series9/spaehroboter.glb";
    let (graph, index) =
        AnimationGraph::from_clip(server.load(GltfAssetLabel::Animation(0).from_asset(path)));
    let animation = Some((graphs.add(graph), index));
    for (i, s) in map.spawns().iter().enumerate() {
        commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                Transform::from_translation(field::position(s.at)).with_scale(Vec3::splat(0.59)),
                Model {
                    paint: paints[s.owner as usize].clone(),
                    animation: animation.clone(),
                },
                Actor::Scout(i as u32 + 1),
                Visibility::Hidden,
            ))
            .observe(configure);
    }
    for base in map.bases() {
        let center =
            field::position(base.at) + Vec3::new(1., 0., 1.) * ((base.size as f32 - 1.) * 0.5);
        let half = base.size / 2;
        commands
            .spawn((
                WorldAssetRoot(
                    server.load(GltfAssetLabel::Scene(0).from_asset("series9/rechenzentrum.glb")),
                ),
                Transform::from_translation(center).with_scale(Vec3::splat(base.size as f32 / 4.4)),
                Model {
                    paint: paints[base.owner as usize].clone(),
                    animation: None,
                },
                Actor::Base(Tile(base.at.0 + half, base.at.1 + half)),
                Visibility::Hidden,
            ))
            .observe(configure);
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    /// Record every completed tick, including multiple steps in one frame.
    #[derive(Resource, Default)]
    struct Trace(Vec<u64>);

    #[test]
    fn bevy_clock_matches_headless_at_multiple_frame_rates() {
        let recording = include_bytes!("../../../fixtures/crossing.json");
        let mut core = Replay::parse(recording).unwrap();
        let mut expected = vec![];
        while core.step().is_some() {
            expected.push(core.state_hash());
        }
        for fps in [4, 24, 60, 144] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                    1. / fps as f64,
                )))
                .insert_resource(Time::<Fixed>::from_hz(5.))
                .insert_resource(Match {
                    replay: Replay::parse(recording).unwrap(),
                    previous: vec![],
                    playback: false,
                })
                .init_resource::<Trace>()
                .add_systems(
                    FixedUpdate,
                    (simulate, |game: Res<Match>, mut trace: ResMut<Trace>| {
                        if trace.0.len() < game.replay.world().tick() as usize {
                            trace.0.push(game.replay.state_hash());
                        }
                    })
                        .chain(),
                );
            for _ in 0..=fps * 8 {
                app.update();
            }
            assert_eq!(app.world().resource::<Trace>().0, expected, "{fps} FPS");
        }
    }
}
