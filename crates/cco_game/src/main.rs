//! Interactive faction battlefield and deterministic recording playback.
mod assets;
mod benchmark;
mod command;
mod controls;
mod editor;
mod effects;
mod field;
mod online;
mod smoke;
mod view;
mod visuals;
use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};
use cco_core::{Contact, Event, Faction, Fog, Product, Replay, Tile};
use command::Phase;
use std::collections::HashMap;
use visuals::{Visual, roster};

/// Run a live match, or open a navigation recording passed on the command line.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut opponent = command::Opponent::default();
    let mut network = None;
    let mut mode = args.next();
    if mode.as_deref() == Some(std::ffi::OsStr::new("--factions")) {
        for slot in &mut opponent.factions {
            let name = args.next().ok_or("expected --factions BLUE RED")?;
            *slot = Faction::parse(name.to_str().ok_or("invalid faction")?)?;
        }
        mode = args.next();
        if let Some(flag) = mode.as_ref()
            && flag != "--arena"
            && flag != "--host"
            && flag != "--join"
        {
            return Err("select factions only for live matches".into());
        }
    }
    let (replay, playback) = match mode {
        Some(flag) if flag == "--benchmark" => {
            let case = args.next().ok_or("expected benchmark case")?;
            if args.next().is_some() {
                return Err("unexpected arguments".into());
            }
            return benchmark::run(case.to_str().ok_or("invalid benchmark")?);
        }
        Some(flag) if flag == "--host" || flag == "--join" => {
            let role = if flag == "--host" {
                cco_network::Role::Host
            } else {
                cco_network::Role::Guest
            };
            let address = args
                .next()
                .and_then(|s| s.to_str()?.parse().ok())
                .ok_or("expected IP:PORT [MAP]")?;
            let map = match args.next() {
                Some(path) => cco_core::Map::parse(&std::fs::read(path)?)?,
                None => cco_core::Map::basin(),
            };
            for p in 0..=1 {
                cco_ai::Analysis::scan(&map, p)?;
            }
            let (link, game) = online::Online::open(role, address, map, opponent.factions)?;
            network = Some(link);
            (game, false)
        }
        Some(flag) if flag == "--editor" => {
            let path = args.next().unwrap_or_else(|| "basin-edit.json".into());
            if args.next().is_some() {
                return Err("expected --editor [FILE]".into());
            }
            return editor::run(path.into());
        }
        Some(flag) if flag == "--arena" => {
            let path = args.next().ok_or("expected --arena FILE")?;
            let map = cco_core::Map::parse(&std::fs::read(path)?)?;
            for p in 0..=1 {
                cco_ai::Analysis::scan(&map, p)?;
            }
            opponent.custom = Some(map.clone());
            opponent.strategy = Some(cco_ai::Bot::Neon);
            (
                Replay::duel(map, 9, [cco_core::Difficulty::Normal; 2])?
                    .with_factions(opponent.factions)?,
                false,
            )
        }
        None => (
            Replay::parse(include_bytes!("../../../fixtures/basin.json"))?
                .into_live()
                .with_factions(opponent.factions)?,
            false,
        ),
        Some(flag) if flag == "--sandbox" => (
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
    let acceptance = network.is_none() && std::env::var("CCO_SMOKE").as_deref() == Ok("release");
    if std::env::var_os("CCO_SMOKE").is_some() {
        std::fs::create_dir_all("target")?;
    }
    let skirmish = replay.world().skirmish().is_some();
    let mut app = App::new();
    let mut controls = controls::Controls::new(skirmish);
    if let Some(link) = &network {
        if link.session.player() == 1 {
            controls.center.x = 5.;
        }
        app.insert_resource(bevy::winit::WinitSettings::continuous());
        if link.smoke {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(200),
            ));
        }
    }
    app.insert_resource(ClearColor(Color::srgb(0.026, 0.043, 0.065)));
    app.add_plugins(DefaultPlugins.set(assets::plugin()?).set(WindowPlugin {
        primary_window: Some(Window {
            title: "CrushConquerAndObliterate".into(),
            ..default()
        }),
        ..default()
    }))
    .insert_resource(Time::<Fixed>::from_hz(cco_network::TICK_HZ.into()))
    .insert_resource(Match {
        opponent,
        network,
        phase: if skirmish && !playback {
            Phase::Setup
        } else {
            Phase::Running
        },
        feedback: String::new(),
        events: vec![],
        muted: false,
        replay,
        playback,
        previous: vec![],
    })
    .insert_resource(controls)
    .add_systems(Startup, (setup, view::setup, field::hud, command::setup))
    .add_systems(FixedUpdate, simulate)
    .add_systems(
        Update,
        (
            online::poll,
            command::panel,
            sync,
            controls::input,
            view::navigate,
            field::refresh,
            effects::show,
            view::capture,
        )
            .chain(),
    );
    if acceptance && skirmish {
        smoke::install(&mut app, playback);
    } else if playback && std::env::var_os("CCO_SMOKE").is_some() && skirmish {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(100),
        ));
    }
    if !app.run().is_success() {
        return Err("game exited with an error".into());
    }
    Ok(())
}

/// Simulation and a single presentation sample for interpolation.
#[derive(Resource)]
struct Match {
    network: Option<online::Online>,
    opponent: command::Opponent,
    replay: Replay,
    playback: bool,
    previous: Vec<Contact>,
    phase: Phase,
    feedback: String,
    events: Vec<Event>,
    muted: bool,
}

/// Advance exactly one logical tick, independent of render frequency.
fn simulate(mut game: ResMut<Match>) {
    if game.phase != Phase::Running || game.replay.finished() {
        return;
    }
    let me = game.player();
    let Match {
        opponent,
        replay,
        network,
        ..
    } = &mut *game;
    let previous = replay.world().contacts(me).collect();
    let events = if let Some(link) = network {
        link.step(replay)
    } else {
        if let Some(brain) = &mut opponent.brain {
            brain.think(replay);
        }
        replay.step()
    };
    let Some(events) = events else {
        // A stalled fixed step must not interpolate the previous move twice.
        game.previous.clear();
        return;
    };
    game.previous = previous;
    if game.playback {
        println!(
            "{} {:016x} {:?}",
            game.replay.world().tick(),
            game.replay.state_hash(),
            events
        );
    }
    game.events.extend(events);
    if game.network.is_none()
        && game
            .replay
            .world()
            .skirmish()
            .is_some_and(|s| s.result.is_some())
    {
        game.phase = Phase::Results;
    }
}

/// A stable visual identity independent of Bevy entity allocation.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Actor {
    Mobile(u32),
    Base(Tile),
    Site(u8, Product),
    Tanker(u8),
}

/// Team material and optional loop attached when the GLB hierarchy arrives.
#[derive(Component)]
struct Model {
    file: &'static str,
    paint: Handle<StandardMaterial>,
    animation: Option<(Handle<AnimationGraph>, AnimationNodeIndex)>,
}

/// Model templates shared by all visual instances.
#[derive(Resource)]
struct Fleet {
    paints: [Handle<StandardMaterial>; 2],
    loops: HashMap<(&'static str, usize), (Handle<AnimationGraph>, AnimationNodeIndex)>,
}

impl Fleet {
    /// Team paint and animation handles are shared across instances.
    fn model(&self, visual: Visual, team: usize) -> Model {
        Model {
            file: visual.file,
            paint: self.paints[team].clone(),
            animation: visual.clip.map(|i| self.loops[&(visual.file, i)].clone()),
        }
    }
}

/// Cache animation graphs and team colors once at startup.
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let paints = [Color::srgb(0.01, 0.65, 1.), Color::srgb(1., 0.12, 0.025)]
        .map(|color| materials.add(color));
    let mut loops = HashMap::new();
    for spec in Faction::ALL.into_iter().flat_map(|f| roster(f).all()) {
        if let Some(i) = spec.clip {
            loops.entry((spec.file, i)).or_insert_with(|| {
                let (graph, index) = AnimationGraph::from_clip(
                    server.load(GltfAssetLabel::Animation(i).from_asset(spec.file)),
                );
                (graphs.add(graph), index)
            });
        }
    }
    commands.insert_resource(Fleet { paints, loops });
}

/// Create visible roots as contacts appear. Remove stale models and their shadows.
fn sync(
    mut commands: Commands,
    game: Res<Match>,
    clock: Res<Time<Fixed>>,
    fleet: Res<Fleet>,
    server: Res<AssetServer>,
    mut models: Query<(Entity, &Actor, &Model, &mut Transform)>,
) {
    let world = game.replay.world();
    let battle = world.skirmish();
    let team = |p: u8| roster(battle.map_or(Faction::Series9, |b| b.sides[p as usize].faction));
    let mut active = vec![];
    let mut draw =
        |actor: Actor, owner: u8, visual: Visual, position: Vec3, scale: f32, direction: Vec3| {
            active.push(actor);
            if let Some((entity, _, model, mut t)) =
                models.iter_mut().find(|(_, a, _, _)| **a == actor)
            {
                if model.file != visual.file {
                    // Menu changes can preserve actor IDs while replacing the roster.
                    commands.entity(entity).despawn();
                } else {
                    t.translation = position;
                    if direction != Vec3::ZERO {
                        t.look_to(direction, Vec3::Y);
                    }
                    return;
                }
            }
            let mut transform =
                Transform::from_translation(position).with_scale(Vec3::splat(scale * visual.scale));
            if direction != Vec3::ZERO {
                transform.look_to(direction, Vec3::Y);
            }
            commands
                .spawn((
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(visual.file))),
                    transform,
                    fleet.model(visual, owner as usize),
                    actor,
                ))
                .observe(configure);
        };
    for unit in world.contacts(game.player()) {
        let to = field::position(unit.at);
        let from = game
            .previous
            .iter()
            .find(|u| u.id == unit.id)
            .map_or(to, |u| field::position(u.at));
        let role = battle.map_or(Product::Scout, |b| b.unit_product(unit.id));
        let alpha = if game.phase == Phase::Running && !game.replay.finished() {
            clock.overstep_fraction()
        } else {
            1.
        };
        draw(
            Actor::Mobile(unit.id),
            unit.owner,
            team(unit.owner).product(role),
            from.lerp(to, alpha),
            1.,
            to - from,
        );
    }
    for base in world.map().unwrap().bases() {
        let half = base.size / 2;
        let t = Tile(base.at.0 + half, base.at.1 + half);
        if world.fog(game.player(), t) == Fog::Visible
            && battle.is_none_or(|b| b.sides[base.owner as usize].hq > 0)
        {
            let center =
                field::position(base.at) + Vec3::new(1., 0., 1.) * ((base.size as f32 - 1.) * 0.5);
            draw(
                Actor::Base(t),
                base.owner,
                team(base.owner).hq,
                center,
                base.size as f32,
                Vec3::ZERO,
            );
        }
    }
    if let Some(b) = battle {
        for p in 0..=1 {
            let side = &b.sides[p as usize];
            for item in [Product::Converter, Product::Factory] {
                let (t, size) = side.faction.foundation(item, p).unwrap();
                let offset = (size as f32 - 1.) * 0.5;
                if side.built(item) && world.fog(game.player(), t) == Fog::Visible {
                    draw(
                        Actor::Site(p, item),
                        p,
                        team(p).product(item),
                        field::position(t) + Vec3::new(offset, 0., offset),
                        size as f32,
                        Vec3::ZERO,
                    );
                }
            }
            if let Some(t) = side.tanker(p)
                && world.fog(game.player(), t) == Fog::Visible
            {
                draw(
                    Actor::Tanker(p),
                    p,
                    team(p).tanker,
                    field::position(t),
                    1.,
                    if (p == 0) == (side.cargo == 0) {
                        Vec3::NEG_X
                    } else {
                        Vec3::X
                    },
                );
            }
        }
    }
    for (entity, actor, _, _) in &models {
        if !active.contains(actor) {
            commands.entity(entity).despawn();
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
    debug!("Model ready: {painted} painted surfaces, animation active: {playing}");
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
                    opponent: Default::default(),
                    replay: Replay::parse(recording).unwrap(),
                    previous: vec![],
                    network: None,
                    playback: false,
                    phase: Phase::Running,
                    feedback: String::new(),
                    events: vec![],
                    muted: true,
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
