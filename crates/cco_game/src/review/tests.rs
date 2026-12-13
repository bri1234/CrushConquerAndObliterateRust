//! Exercise the real transport, command panel and fixed schedule without a GPU.
use super::*;
use crate::{command, simulate};
use cco_core::Replay;

fn viewer(bytes: &[u8]) -> App {
    let mut app = App::new();
    app.insert_resource(Match {
        network: None,
        opponent: Default::default(),
        replay: Replay::parse(bytes).unwrap(),
        previous: vec![],
        phase: Phase::Running,
        feedback: String::new(),
        events: vec![],
        muted: true,
        playback: true,
        revision: 0,
    })
    .init_resource::<Time<Virtual>>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<Controls>()
    .init_resource::<command::Slot>()
    .add_systems(Startup, (command::setup, setup))
    .add_systems(Update, (drive, command::panel).chain())
    .add_systems(FixedUpdate, simulate);
    app.world_mut().spawn(Window::default());
    app.update();
    app
}

fn press(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
}

fn here(app: &App) -> &Replay {
    &app.world().resource::<Match>().replay
}

#[test]
fn jumps_match_linear_playback_for_all_recording_generations() {
    for bytes in [
        include_bytes!("../../../../fixtures/crossing.json").as_slice(),
        include_bytes!("../../../../fixtures/network.json").as_slice(),
        include_bytes!("../../../../fixtures/airlift.json").as_slice(),
        include_bytes!("../../../../fixtures/arena42.json").as_slice(),
        include_bytes!("../../../../fixtures/v4-ford.json").as_slice(),
    ] {
        let mut linear = Replay::parse(bytes).unwrap();
        let mut hashes = vec![linear.state_hash()];
        while linear.step().is_some() {
            hashes.push(linear.state_hash());
        }
        let last = linear.world().tick();
        let mut app = viewer(bytes);
        let recording = here(&app).recording();
        press(&mut app, KeyCode::Space);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(here(&app).world().tick(), 0);
        for (key, tick) in [
            (KeyCode::ArrowLeft, 0),
            (KeyCode::ArrowRight, 1),
            (KeyCode::End, last),
            (KeyCode::ArrowLeft, last - 1),
            (KeyCode::Home, 0),
            (KeyCode::End, last),
        ] {
            press(&mut app, key);
            for _ in 0..1000 {
                if here(&app).world().tick() == tick {
                    break;
                }
                app.update();
            }
            assert_eq!(here(&app).world().tick(), tick);
            assert_eq!(here(&app).state_hash(), hashes[tick as usize]);
            assert!(app.world().resource::<Match>().events.is_empty());
            assert!(app.world().resource::<Match>().previous.is_empty());
            assert!(app.world().resource::<Time<Virtual>>().is_paused());
        }
        press(&mut app, KeyCode::Space);
        assert_eq!(here(&app).world().tick(), 0);
        assert!(!app.world().resource::<Time<Virtual>>().is_paused());
        press(&mut app, KeyCode::Digit1);
        press(&mut app, KeyCode::KeyQ);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(here(&app).state_hash(), hashes[1]);
        assert!(here(&app).recording() == recording);
    }
}

#[test]
fn rate_and_ten_second_jumps_do_not_issue_orders() {
    let mut app = viewer(include_bytes!("../../../../fixtures/v4-network.json"));
    for (key, expected) in [
        (KeyCode::ArrowDown, 0.5),
        (KeyCode::ArrowDown, 0.25),
        (KeyCode::ArrowDown, 0.25),
        (KeyCode::ArrowUp, 0.5),
        (KeyCode::ArrowUp, 1.),
        (KeyCode::ArrowUp, 2.),
        (KeyCode::ArrowUp, 4.),
        (KeyCode::ArrowUp, 4.),
    ] {
        press(&mut app, key);
        assert_eq!(
            app.world().resource::<Time<Virtual>>().relative_speed(),
            expected
        );
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    press(&mut app, KeyCode::ArrowRight);
    for _ in 0..50 {
        if here(&app).world().tick() == 50 {
            break;
        }
        app.update();
    }
    assert_eq!(here(&app).world().tick(), 50);
    assert!(app.world().resource::<Match>().phase == Phase::Paused);
}

#[test]
fn rail_and_buttons_share_the_drawn_rectangles() {
    for width in [720., 1280.] {
        let mut window = Window::default();
        window.resolution.set(width, 720.);
        let outer = bounds(&window);
        let rail = Part::Rail.rect(outer, 0.);
        for (fraction, tick) in [(0., 0), (0.5, 50), (1., 100)] {
            let at = vec2(rail.min.x + fraction * rail.width(), rail.center().y);
            assert_eq!(clicked(outer, at, 100), Some(Action::Jump(tick)));
        }
        for (i, (action, _)) in BUTTONS.into_iter().enumerate() {
            assert_eq!(
                clicked(outer, Part::Button(i).rect(outer, 0.).center(), 100),
                Some(action)
            );
        }
    }
}

#[test]
fn opening_a_recording_is_read_only_even_with_a_configured_opponent() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/v4-network.json");
    let mut app = viewer(include_bytes!("../../../../fixtures/airlift.json"));
    press(&mut app, KeyCode::Escape);
    {
        let mut game = app.world_mut().resource_mut::<Match>();
        assert!(!game.playback && game.phase == Phase::Setup);
        game.opponent.strategy = Some(cco_ai::Bot::Helium);
        game.replay = game.opponent.start();
        let initial = game.replay.state_hash();
        assert!(
            open(
                &mut game,
                &mut Controls::default(),
                &source.with_extension("absent")
            )
            .is_err()
        );
        assert_eq!(game.replay.state_hash(), initial);
        open(&mut game, &mut Controls::default(), &source).unwrap();
    }
    let bytes = here(&app).recording();
    for _ in 0..15 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    assert!(bytes == here(&app).recording());
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::Space);
    press(&mut app, KeyCode::Escape);
    let clock = app.world().resource::<Time<Virtual>>();
    assert_eq!(clock.relative_speed(), 1.);
    assert!(!clock.is_paused());
    let game = app.world().resource::<Match>();
    assert!(game.phase == Phase::Setup && !game.playback && game.opponent.brain.is_some());
}

#[test]
fn partial_and_early_terminal_battles_use_the_actual_end() {
    let source = include_bytes!("../../../../fixtures/v4-network.json");
    let mut full = Replay::parse(source).unwrap();
    for _ in 0..15 {
        full.step().unwrap();
    }
    let mut partial = viewer(&full.completed_recording().unwrap());
    press(&mut partial, KeyCode::End);
    for _ in 0..50 {
        if here(&partial).finished() {
            break;
        }
        partial.update();
    }
    assert!(partial.world().resource::<Match>().phase == Phase::Paused);
    assert_eq!(here(&partial).state_hash(), full.state_hash());
    let mut log: serde_json::Value = serde_json::from_slice(source).unwrap();
    log["ticks"] = 1800.into();
    let mut app = viewer(&serde_json::to_vec(&log).unwrap());
    press(&mut app, KeyCode::End);
    for _ in 0..500 {
        if here(&app).finished() {
            break;
        }
        app.update();
    }
    assert_eq!(here(&app).world().tick(), 195);
    assert!(app.world().resource::<Match>().phase == Phase::Results);
    press(&mut app, KeyCode::Home);
    let world = app.world_mut();
    let mut widgets = world.query::<(&Part, &Text)>();
    assert!(
        widgets
            .iter(world)
            .any(|(p, t)| matches!(p, Part::Counter) && t.0 == "Tick 0 / 195")
    );
}
