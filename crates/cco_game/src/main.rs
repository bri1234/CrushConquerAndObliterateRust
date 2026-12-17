//! Interactive faction battlefield and deterministic recording playback.
mod arena;
mod assets;
mod benchmark;
mod command;
mod controls;
mod editor;
mod effects;
mod field;
mod models;
mod online;
mod orders;
mod palette;
mod review;
mod smoke;
mod terrain;
mod view;
mod visuals;
use bevy::prelude::*;
use cco_core::{Contact, Event, Faction, Replay};
use command::Phase;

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
            && flag != "--random"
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
            if let Some(path) = args.next() {
                opponent.arena = arena::Arena::load(path)?;
            }
            let (map, seed) = opponent.arena.resolve();
            let (link, game) = online::Online::open(role, address, map, seed, opponent.factions)?;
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
        Some(flag) if flag == "--arena" || flag == "--random" => {
            let value = args
                .next()
                .ok_or("expected --arena FILE or --random SEED")?;
            opponent.arena = if flag == "--random" {
                arena::Arena::Random(value.to_str().ok_or("expected an unsigned seed")?.parse()?)
            } else {
                arena::Arena::load(value)?
            };
            opponent.strategy = Some(cco_ai::Bot::Neon);
            (opponent.start(), false)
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
                Replay::battlefield(
                    cco_core::landscape::MapFile::parse(&std::fs::read(path)?)?.into_battle()?,
                    9,
                )?,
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
    let player = network.as_ref().map_or(0, |link| link.session.player());
    let controls = controls::Controls::new(replay.world(), player);
    if let Some(link) = &network {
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
        revision: 0,
        replay,
        playback,
        previous: vec![],
    })
    .insert_resource(controls)
    .init_resource::<command::Slot>()
    .add_systems(
        Startup,
        (
            models::setup,
            view::setup,
            field::hud,
            command::setup,
            review::setup,
        ),
    )
    .add_systems(FixedUpdate, simulate)
    .add_systems(
        Update,
        (
            online::poll,
            controls::formation_shortcut,
            review::drive,
            command::panel,
            models::sync,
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
    /// Invalidate cached presentation data after replacing the world.
    revision: u64,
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
        previous,
        playback,
        ..
    } = &mut *game;
    previous.clear();
    previous.extend(replay.world().contacts(me));
    let events = if let Some(link) = network {
        link.step(replay)
    } else {
        if !*playback && let Some(brain) = &mut opponent.brain {
            brain.think(replay);
        }
        replay.step()
    };
    let Some(events) = events else {
        // A stalled fixed step must not interpolate the previous move twice.
        game.previous.clear();
        return;
    };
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
                    revision: 0,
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
