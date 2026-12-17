use super::*;
use crate::simulate;
use cco_core::Outcome;

/// Dispatch an actual command-row shortcut without advancing the simulation.
fn press(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
}

/// Drive the same UI systems as the graphical executable without a renderer.
fn client(replay: Replay, network: Option<crate::online::Online>) -> App {
    let mut app = App::new();
    app.insert_resource(Match {
        opponent: Default::default(),
        replay,
        network,
        playback: false,
        previous: vec![],
        phase: Phase::Setup,
        feedback: String::new(),
        events: vec![],
        muted: true,
        revision: 0,
    })
    .init_resource::<Time<Virtual>>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<Controls>()
    .init_resource::<Slot>()
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            crate::online::poll,
            crate::controls::formation_shortcut,
            panel,
        )
            .chain(),
    )
    .add_systems(FixedUpdate, simulate);
    app.world_mut().spawn(Window::default());
    app.update();
    app
}

/// Two independent graphical clients sharing only a loopback connection.
fn loopback_clients() -> [App; 2] {
    use cco_network::{Role, Session};
    let (host, blue) = Session::open(
        Role::Host,
        "127.0.0.1:0".parse().unwrap(),
        cco_core::Map::basin(),
        9,
    )
    .unwrap();
    let (guest, red) =
        Session::open(Role::Guest, host.address(), cco_core::Map::basin(), 9).unwrap();
    let link = |session| {
        Some(crate::online::Online {
            session,
            smoke: false,
            archive: None,
        })
    };
    [client(blue, link(host)), client(red, link(guest))]
}

#[test]
fn lobby_shortcuts_and_guest_purchase_use_the_assigned_seat() {
    use std::time::{Duration, Instant};
    let [mut a, mut b] = loopback_clients();
    press(&mut a, KeyCode::Enter);
    press(&mut b, KeyCode::KeyH);
    assert!(b.world().resource::<Match>().phase == Phase::Setup);
    press(&mut b, KeyCode::Enter);
    let start = Instant::now();
    let mut submitted = false;
    loop {
        for app in [&mut a, &mut b] {
            app.update();
            app.world_mut().run_schedule(FixedUpdate);
        }
        if !submitted && b.world().resource::<Match>().phase == Phase::Running {
            press(&mut b, KeyCode::Space);
            assert!(b.world().resource::<Match>().phase == Phase::Running);
            let items = rows(b.world().resource::<Match>(), &Controls::default());
            assert!(
                !items
                    .iter()
                    .any(|r| matches!(r.intent, Some((_, Intent::Load | Intent::Save))))
            );
            press(&mut b, KeyCode::Digit1);
            submitted = true;
        }
        if [&a, &b]
            .iter()
            .all(|app| app.world().resource::<Match>().replay.world().tick() >= 4)
        {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    for app in [a, b] {
        let game = app.world().resource::<Match>();
        let [blue, red] = &game.replay.world().skirmish().unwrap().sides;
        assert_eq!(blue.credits(), 240);
        assert_eq!(red.credits(), 240 - Product::Converter.cost());
    }
}

#[test]
fn faction_shortcuts_change_the_opening_and_survive_recording() {
    let mut app = client(
        Replay::parse(include_bytes!("../../../../fixtures/basin.json"))
            .unwrap()
            .into_live(),
        None,
    );
    for faction in [Faction::Survivors, Faction::Mutants, Faction::Relay] {
        press(&mut app, KeyCode::KeyF);
        press(&mut app, KeyCode::KeyG);
        let game = app.world().resource::<Match>();
        assert_eq!(game.opponent.factions, [faction; 2]);
        assert_eq!(
            game.replay
                .world()
                .skirmish()
                .unwrap()
                .sides
                .each_ref()
                .map(|s| s.faction),
            [faction; 2]
        );
    }
    let game = app.world().resource::<Match>();
    assert_eq!(game.replay.world().health(1), Some(12));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Digit2);
    for _ in 0..18 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    press(&mut app, KeyCode::Digit1);
    for _ in 0..70 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let game = app.world().resource::<Match>();
    let battle = game.replay.world().skirmish().unwrap();
    assert!(
        battle
            .sides
            .iter()
            .all(|side| side.built(cco_core::Product::Converter)
                && side.built(cco_core::Product::Factory))
    );
    assert_eq!(battle.sides[0].delivered, 64);
    let mut replay = Replay::parse(&game.replay.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(replay.state_hash(), game.replay.state_hash());
}

#[test]
fn random_setup_keeps_the_preview_and_can_return_to_the_script() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::KeyR);
    press(&mut app, KeyCode::KeyT);
    let game = app.world().resource::<Match>();
    assert_eq!(game.replay.world().map(), Some(&cco_core::Map::basin()));
    assert!(game.opponent.strategy.is_none());
    press(&mut app, KeyCode::KeyR);
    let game = app.world().resource::<Match>();
    let Arena::Random(seed) = game.opponent.arena else {
        panic!("expected a generated arena")
    };
    let map = cco_core::Map::arena(seed);
    assert_eq!(game.replay.world().map(), Some(&map));
    press(&mut app, KeyCode::KeyG);
    for _ in 0..4 {
        press(&mut app, KeyCode::KeyB);
    }
    press(&mut app, KeyCode::Enter);
    for _ in 0..55 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let game = app.world().resource::<Match>();
    assert_eq!(game.replay.world().map(), Some(&map));
    let red = &game.replay.world().skirmish().unwrap().sides[1];
    assert_eq!(red.faction, Faction::Survivors);
    assert!(red.built(cco_core::Product::Factory) && red.delivered > 0);
}

#[test]
fn manual_shortcuts_wait_for_a_confirmed_position() {
    let mut app = client(Opponent::default().start(), None);
    for key in [KeyCode::Enter, KeyCode::KeyP, KeyCode::Digit1] {
        press(&mut app, key);
    }
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        app.world().resource::<Controls>().placing,
        Some(Product::Converter)
    );
    assert_eq!(
        app.world()
            .resource::<Match>()
            .replay
            .world()
            .skirmish()
            .unwrap()
            .sides[0]
            .credits(),
        240
    );
    press(&mut app, KeyCode::KeyP);
    assert!(app.world().resource::<Controls>().placing.is_none());
}

#[test]
fn menu_to_victory_and_new_match() {
    let mut app = client(
        Replay::parse(include_bytes!("../../../../fixtures/basin.json"))
            .unwrap()
            .into_live(),
        None,
    );
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Match>().replay.world().tick(), 0);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Space);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Match>().replay.world().tick(), 0);
    press(&mut app, KeyCode::Space);
    for tick in 0..210 {
        let key = match tick {
            0 => Some(KeyCode::Digit1),
            16 => Some(KeyCode::Digit2),
            37 | 55 | 94 | 135 | 163 | 190 => Some(KeyCode::Digit4),
            120 => Some(KeyCode::KeyQ),
            _ => None,
        };
        if let Some(key) = key {
            press(&mut app, key);
        }
        app.world_mut().run_schedule(FixedUpdate);
    }
    let game = app.world().resource::<Match>();
    assert!(game.phase == Phase::Results);
    assert_eq!(
        game.replay.world().skirmish().unwrap().result,
        Some(Outcome::Winner(0))
    );
    let mut replay = Replay::parse(&game.replay.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(replay.state_hash(), game.replay.state_hash());
    press(&mut app, KeyCode::Enter);
    let reset = app.world().resource::<Match>();
    assert!(reset.phase == Phase::Setup);
    assert_eq!(reset.replay.world().tick(), 0);

    // A selected bot must emit recorded orders without invoking the M4 script.
    press(&mut app, KeyCode::KeyB);
    press(&mut app, KeyCode::KeyL);
    press(&mut app, KeyCode::Enter);
    for _ in 0..50 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let live = app.world().resource::<Match>();
    assert_eq!(live.opponent.strategy, Some(cco_ai::Bot::Neon));
    let red = &live.replay.world().skirmish().unwrap().sides[1];
    assert_eq!(red.skill, Some(cco_core::Difficulty::High));
    assert!(red.built(cco_core::Product::Factory));
    let mut recorded = Replay::parse(&live.replay.completed_recording().unwrap()).unwrap();
    while recorded.step().is_some() {}
    assert_eq!(live.replay.state_hash(), recorded.state_hash());
}

#[test]
fn advanced_shortcuts_open_a_site_preview_even_in_auto_mode() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Digit1);
    for _ in 0..15 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    press(&mut app, KeyCode::Tab);
    let controls = app.world().resource::<Controls>();
    assert!(controls.page == 1 && !controls.manual);
    press(&mut app, KeyCode::Digit5);
    assert_eq!(
        app.world().resource::<Controls>().placing,
        Some(Product::Turbine)
    );
    press(&mut app, KeyCode::Tab);
    assert!(app.world().resource::<Controls>().placing.is_none());
    press(&mut app, KeyCode::Digit5);
    assert_eq!(
        app.world().resource::<Controls>().placing,
        Some(Product::Turbine)
    );
    let game = app.world().resource::<Match>();
    assert_eq!(
        game.replay.world().skirmish().unwrap().sides[0].credits(),
        160
    );
}

#[test]
fn formation_shortcut_works_over_panel_and_ignores_pause() {
    use cco_core::Formation;
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    let mut windows = app.world_mut().query::<&mut Window>();
    let mut window = windows.single_mut(app.world_mut()).unwrap();
    let pointer = Vec2::new(window.width() - 15., 40.);
    assert!(over_panel(pointer, window.width()));
    window.set_cursor_position(Some(pointer));
    for expected in [Formation::Line, Formation::Column, Formation::Compact] {
        press(&mut app, KeyCode::KeyF);
        assert_eq!(app.world().resource::<Controls>().formation, expected);
    }
    press(&mut app, KeyCode::Space);
    press(&mut app, KeyCode::KeyF);
    assert_eq!(
        app.world().resource::<Controls>().formation,
        Formation::Compact
    );
}

#[test]
fn append_and_halt_use_the_active_selection() {
    use cco_core::Tile;
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    app.world_mut().resource_mut::<Controls>().selected.push(1);
    app.world_mut()
        .resource_scope(|world, mut game: Mut<Match>| {
            let controls = world.resource::<Controls>();
            crate::controls::order_move(&mut game, controls, Tile(10, 11), false);
            crate::controls::order_move(&mut game, controls, Tile(10, 13), true);
        });
    app.world_mut().run_schedule(FixedUpdate);
    let stops = |app: &App| {
        app.world()
            .resource::<Match>()
            .replay
            .world()
            .waypoints(0, 1)
            .count()
    };
    assert_eq!(stops(&app), 2);
    press(&mut app, KeyCode::KeyH);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(stops(&app), 0);
}

#[test]
fn glider_shortcut_board_and_unload_share_the_game_commands() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    for (key, ticks) in [
        (KeyCode::Digit1, 15),
        (KeyCode::Digit2, 20),
        (KeyCode::Tab, 0),
        (KeyCode::Digit9, 20),
    ] {
        press(&mut app, key);
        for _ in 0..ticks {
            app.world_mut().run_schedule(FixedUpdate);
        }
    }
    assert!(crate::controls::board_selection(
        &mut app.world_mut().resource_mut::<Match>(),
        &[1],
        3
    ));
    for _ in 0..6 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    assert_eq!(
        app.world()
            .resource::<Match>()
            .replay
            .world()
            .flight(0, 3)
            .unwrap()
            .used(),
        3
    );
    app.world_mut().resource_mut::<Controls>().selected.push(3);
    press(&mut app, KeyCode::KeyU);
    app.world_mut().run_schedule(FixedUpdate);
    assert!(
        app.world()
            .resource::<Match>()
            .replay
            .world()
            .tile(1)
            .is_some()
    );
}

#[test]
fn local_browser_handles_bad_documents_pages_and_skirmish_setup() {
    use cco_core::landscape::{Landscape, Surface};
    use std::fs;
    let dir = std::env::temp_dir().join(format!(
        "cco-browser-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let layout = Landscape::new(32, 16, vec![vec![Surface::Open; 32]; 16], vec![]).unwrap();
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::KeyC);
    press(&mut app, KeyCode::Escape);
    assert!(app.world().resource::<Match>().opponent.catalog.is_none());
    fs::write(dir.join("report.json"), "{}").unwrap();
    let sub = dir.join("singleplayer");
    fs::create_dir(&sub).unwrap();
    for i in 0..9 {
        fs::write(
            sub.join(format!("{i}.json")),
            if i == 8 { layout.document() } else { vec![] },
        )
        .unwrap();
    }
    app.world_mut().resource_mut::<Match>().opponent.catalog = Some(catalog::Catalog::open(&dir));
    press(&mut app, KeyCode::Digit1);
    assert!(app.world().resource::<Match>().opponent.catalog.is_some());
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::Digit1);
    press(&mut app, KeyCode::Enter);
    let game = app.world().resource::<Match>();
    assert_eq!(
        game.replay.world().map().unwrap(),
        &layout.skirmish().unwrap()
    );
    assert!(game.opponent.brain.is_some() && game.phase == Phase::Running);
    for i in 0..9 {
        fs::remove_file(sub.join(format!("{i}.json"))).unwrap();
    }
    fs::remove_dir(sub).unwrap();
    fs::remove_file(dir.join("report.json")).unwrap();
    fs::remove_dir(dir).unwrap();
}

/// Use a new client and an isolated save path for each UI round trip.
fn local_client(path: &std::path::Path) -> App {
    let mut app = client(Opponent::default().start(), None);
    app.insert_resource(Slot(path.to_owned()));
    app
}

#[test]
fn save_resume_rebuilds_script_and_bot_before_the_next_batch() {
    for case in 0..3 {
        let path =
            std::env::temp_dir().join(format!("cco-ui-save-{}-{case}.json", std::process::id()));
        let mut a = local_client(&path);
        if case != 0 {
            let mut game = a.world_mut().resource_mut::<Match>();
            game.opponent.strategy = Some(cco_ai::Bot::Argon);
            game.opponent.level = cco_core::Difficulty::High;
            game.opponent.factions = [Faction::Survivors, Faction::Mutants];
            game.opponent.arena = if case == 1 {
                Arena::Random(42)
            } else {
                Arena::Document(
                    cco_core::Map::rectangle(24, 36, 20).unwrap(),
                    "training".into(),
                )
            };
        }
        press(&mut a, KeyCode::KeyH);
        press(&mut a, KeyCode::Digit1);
        for _ in 0..91 {
            a.world_mut().run_schedule(FixedUpdate);
        }
        press(&mut a, KeyCode::Digit2);
        press(&mut a, KeyCode::F5);
        assert!(path.exists());
        let mut b = local_client(&path);
        press(&mut b, KeyCode::F8);
        let game = b.world().resource::<Match>();
        assert!(game.phase == Phase::Paused, "{}", game.feedback);
        assert_eq!(game.replay.world().tick(), 91);
        assert_eq!(b.world().resource::<Time<Virtual>>().relative_speed(), 0.5);
        assert!(b.world().resource::<Time<Virtual>>().is_paused());
        press(&mut b, KeyCode::Space);
        for _ in 0..120 {
            for app in [&mut a, &mut b] {
                app.world_mut().run_schedule(FixedUpdate);
            }
            let left = &a.world().resource::<Match>().replay;
            let right = &b.world().resource::<Match>().replay;
            assert_eq!(left.state_hash(), right.state_hash());
        }
        assert!(
            a.world().resource::<Match>().replay.recording()
                == b.world().resource::<Match>().replay.recording()
        );
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn failed_save_and_corrupt_load_leave_last_good_state_intact() {
    let path = std::env::temp_dir().join(format!("cco-ui-broken-{}.json", std::process::id()));
    let mut app = local_client(&path);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Space);
    press(&mut app, KeyCode::F5);
    let bytes = std::fs::read(&path).unwrap();
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::File::create_new(&tmp).unwrap();
    press(&mut app, KeyCode::F5);
    assert_eq!(app.world().resource::<Match>().feedback, "Save failed");
    assert!(std::fs::read(&path).unwrap() == bytes);
    std::fs::remove_file(tmp).unwrap();
    press(&mut app, KeyCode::Space);
    app.world_mut().run_schedule(FixedUpdate);
    press(&mut app, KeyCode::Space);
    press(&mut app, KeyCode::F8);
    assert_eq!(app.world().resource::<Match>().replay.world().tick(), 0);
    let mut damaged: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    damaged["data"]["slow"] = true.into();
    std::fs::write(&path, serde_json::to_vec(&damaged).unwrap()).unwrap();
    press(&mut app, KeyCode::F8);
    let game = app.world().resource::<Match>();
    assert!(game.phase == Phase::Paused && game.feedback.starts_with("Load failed"));
    assert_eq!(game.revision, 1);
    assert_eq!(app.world().resource::<Time<Virtual>>().relative_speed(), 1.);
    app.world_mut().resource_mut::<Match>().playback = true;
    press(&mut app, KeyCode::F5);
    press(&mut app, KeyCode::F8);
    assert_eq!(app.world().resource::<Match>().revision, 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn industry_page_and_hotkeys_share_the_placement_path() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Digit1);
    for _ in 0..15 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    let controls = app.world().resource::<Controls>();
    assert_eq!(PAGES[controls.page].0, "Industry");
    assert!(
        rows(app.world().resource::<Match>(), controls)
            .iter()
            .any(|r| r.text.contains("Macro factory"))
    );
    press(&mut app, KeyCode::KeyJ);
    assert_eq!(
        app.world().resource::<Controls>().placing,
        Some(Product::Lab)
    );
}

#[test]
fn lab_orders_show_progress_and_block_repeats() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Digit1);
    for _ in 0..15 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.world_mut()
        .resource_mut::<Match>()
        .replay
        .command(Action::Place(Product::Lab, cco_core::Tile(3, 6)));
    for _ in 0..16 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    for _ in 0..3 {
        press(&mut app, KeyCode::Tab);
    }
    press(&mut app, KeyCode::KeyR);
    for _ in 0..10 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let items = rows(
        app.world().resource::<Match>(),
        app.world().resource::<Controls>(),
    );
    assert!(items.iter().any(|r| r.text.contains("Refining  50%")));
    press(&mut app, KeyCode::KeyR);
    assert_eq!(
        app.world().resource::<Match>().feedback,
        "Research already queued"
    );
}

#[test]
fn defensive_page_exposes_all_sites_and_opens_a_wall_preview() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Digit1);
    for _ in 0..15 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    for _ in 0..4 {
        press(&mut app, KeyCode::Tab);
    }
    let items = rows(
        app.world().resource::<Match>(),
        app.world().resource::<Controls>(),
    );
    assert_eq!(
        items.iter().filter(|r| r.text.contains("active")).count(),
        3
    );
    press(&mut app, KeyCode::KeyZ);
    assert_eq!(
        app.world().resource::<Controls>().placing,
        Some(Product::Wall)
    );
}

#[test]
fn panel_and_cursor_explain_the_same_missing_prerequisite() {
    let mut app = client(Opponent::default().start(), None);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Digit2);
    let game = app.world().resource::<Match>();
    let error = game
        .replay
        .world()
        .plan_site(0, Product::Factory, cco_core::Tile(8, 12))
        .unwrap_err();
    assert_eq!(game.feedback, "Build site 1 first");
    assert_eq!(placement_message(error), game.feedback);
    assert_eq!(
        placement_message(cco_core::PlacementError::Blocked),
        "Site blocked or unseen"
    );

    for _ in 0..3 {
        press(&mut app, KeyCode::Tab);
    }
    let items = rows(
        app.world().resource::<Match>(),
        app.world().resource::<Controls>(),
    );
    assert!(
        items
            .iter()
            .any(|r| r.disabled && r.text.contains("Build a lab first"))
    );
}

#[test]
fn read_only_and_paused_sessions_reject_player_orders() {
    let mut app = client(Opponent::default().start(), None);
    let mut game = app.world_mut().resource_mut::<Match>();
    let original = game.replay.recording();
    for (phase, playback) in [
        (Phase::Setup, false),
        (Phase::Running, true),
        (Phase::Paused, false),
        (Phase::Results, false),
    ] {
        game.phase = phase;
        game.playback = playback;
        assert!(!game.submit(Orders::Stop(&[1])));
        assert!(!game.submit(Orders::Actions(&[Action::Purchase(Product::Converter)])));
    }
    assert_eq!(game.replay.recording(), original);
}

#[test]
fn local_and_loopback_batches_match_and_overflow_is_atomic() {
    use cco_core::{Map, Tile};
    use cco_network::PER_TICK;
    use std::time::{Duration, Instant};

    // Once each client completes the requested tick, stop polling it before the
    // next batch is sealed. Both clients can then accept orders for that tick.
    fn advance(pair: &mut [App; 2], tick: u32) {
        let start = Instant::now();
        while pair
            .iter()
            .any(|app| app.world().resource::<Match>().replay.world().tick() < tick)
        {
            for app in pair.iter_mut() {
                if app.world().resource::<Match>().replay.world().tick() < tick {
                    app.update();
                    app.world_mut().run_schedule(FixedUpdate);
                }
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    let mut pair = loopback_clients();
    for app in &mut pair {
        press(app, KeyCode::Enter);
    }
    advance(&mut pair, 1);
    let mut local = client(Replay::multiplayer(Map::basin(), 9).unwrap(), None);
    local.world_mut().resource_mut::<Match>().phase = Phase::Running;
    local.world_mut().run_schedule(FixedUpdate);

    for app in [&mut local, &mut pair[0]] {
        let mut game = app.world_mut().resource_mut::<Match>();
        assert!(game.submit(Orders::Actions(&[
            Action::Place(Product::Converter, Tile(3, 6)),
            Action::Cancel,
            Action::Purchase(Product::Converter),
        ])));
        assert!(game.submit(Orders::March(&[(1, Tile(9, 11))])));
        assert!(game.submit(Orders::Waypoint(&[(1, Tile(10, 11))])));
        assert!(game.submit(Orders::Stop(&[1; PER_TICK - 6])));
        if game.network.is_some() {
            // Only one slot remains. Neither member of this group may leak through.
            assert!(!game.submit(Orders::Stop(&[1, 2])));
            assert_eq!(game.feedback, "Order batch full");
        }
        assert!(game.submit(Orders::Actions(&[Action::Assault])));
    }
    local.world_mut().run_schedule(FixedUpdate);
    advance(&mut pair, 2);
    let expected = &local.world().resource::<Match>().replay;
    for app in &pair {
        let actual = &app.world().resource::<Match>().replay;
        assert_eq!(actual.recording(), expected.recording());
        assert_eq!(actual.state_hash(), expected.state_hash());
    }
}
