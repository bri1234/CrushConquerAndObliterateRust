//! Regression cases for deterministic routing and information boundaries.
use cco_core::{Fog, Map, Replay, SIDE, Tile};
use serde_json::{Value, json};

const CROSSING: &[u8] = include_bytes!("../../../fixtures/crossing.json");

#[test]
fn formation_crosses_water_and_avoids_occupied_tiles() {
    let mut r = Replay::parse(CROSSING).unwrap();
    let mut old = vec![];
    while r.step().is_some() {
        let w = r.world();
        let positions: Vec<_> = (1..=7).map(|id| w.tile(id).unwrap()).collect();
        for (i, &(x, y)) in positions.iter().enumerate() {
            assert!(w.map().unwrap().passable(Tile(x, y)));
            assert!(!positions[..i].contains(&(x, y)));
            if let Some(&(a, b)) = old.get(i) {
                assert!(x.abs_diff(a) + y.abs_diff(b) <= 1);
            }
        }
        old = positions;
    }
    for &(x, y) in &old[..4] {
        assert!(x.abs_diff(15) + y.abs_diff(14) <= 1, "{old:?}");
    }
}

#[test]
fn map_validation_and_seeded_generation() {
    for seed in 0..50 {
        let map = Map::generate(seed);
        assert_eq!(map, Map::parse(&serde_json::to_vec(&map).unwrap()).unwrap());
        assert_ne!(map, Map::generate(seed + 1));
    }
    let input: Value = serde_json::from_slice(CROSSING).unwrap();
    for at in [[4, 11], [12, 11], [9, 11], [255, 255], [7, 9]] {
        let mut map = input["map"].clone();
        map["spawns"][0]["at"] = json!(at);
        assert!(Map::parse(&serde_json::to_vec(&map).unwrap()).is_err());
    }
}

#[test]
fn placement_checks_whole_footprint() {
    let r = Replay::parse(CROSSING).unwrap();
    let w = r.world();
    assert!(w.can_place(Tile(0, 0), 3));
    for (tile, size) in [
        (Tile(3, 9), 2),
        (Tile(9, 10), 1),
        (Tile(7, 9), 1),
        (Tile(11, 10), 2),
        (Tile(SIDE - 1, 0), 2),
        (Tile(1, 1), 255),
    ] {
        assert!(!w.can_place(tile, size));
    }
}

/// Clear the demonstration orders to test a live session.
fn live() -> Replay {
    let mut input: Value = serde_json::from_slice(CROSSING).unwrap();
    input["commands"] = json!([]);
    Replay::parse(&serde_json::to_vec(&input).unwrap()).unwrap()
}

#[test]
fn blocked_goal_and_replayed_live_orders() {
    let mut r = live();
    r.move_group(&[1, 1], Tile(12, 10));
    let mut replay = Replay::parse(&r.recording()).unwrap();
    while r.step().is_some() {
        replay.step().unwrap();
        assert_eq!(r.state_hash(), replay.state_hash());
    }
    assert_eq!(r.world().tile(1), Some((11, 10)));
}

#[test]
fn contacts_disappear_but_exploration_survives_restore() {
    let mut r = live();
    assert!(r.world().contacts(0).any(|c| c.id == 5));
    assert!(!r.world().contacts(0).any(|c| c.id == 7));
    r.move_group(&[1, 2, 3, 4], Tile(4, 5));
    for _ in 0..12 {
        r.step().unwrap();
    }
    assert!(r.world().contacts(0).all(|c| c.owner == 0));
    assert_eq!(r.world().fog(0, Tile(15, 11)), Fog::Explored);
    let mut other = Replay::parse(&r.recording()).unwrap();
    other.restore(&r.snapshot()).unwrap();
    assert_eq!(r.state_hash(), other.state_hash());
    assert_eq!(other.world().contacts(0).count(), 4);
}

#[test]
fn recorded_session_omits_pending_orders() {
    let mut game = Replay::parse(CROSSING).unwrap().into_live();
    assert!(game.completed_recording().is_none());
    game.move_group(&[4, 3, 2, 1], Tile(15, 14));
    for _ in 0..10 {
        game.step().unwrap();
    }
    game.move_group(&[1], Tile(1, 1));
    let mut replay = Replay::parse(&game.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(replay.world().tick(), 10);
    assert_eq!(replay.state_hash(), game.state_hash());
}

#[test]
fn contested_tile_goes_to_lower_id_and_swaps_never_overlap() {
    let mut game = live();
    game.move_group(&[3, 1], Tile(10, 11));
    for _ in 0..2 {
        game.step().unwrap();
    }
    assert_eq!(game.world().tile(1), Some((10, 11)));
    assert_ne!(game.world().tile(3), Some((10, 11)));
    game.move_group(&[1], Tile(9, 11));
    game.move_group(&[2], Tile(10, 11));
    game.step().unwrap();
    assert_ne!(game.world().tile(1), game.world().tile(2));
}

#[test]
fn standalone_and_generated_maps_have_the_same_recorded_outcomes() {
    let map = Map::generate(123);
    let mut live = Replay::battlefield(map, 123).unwrap();
    live.move_group(&[1, 2], Tile(13, 11));
    let mut input: Value = serde_json::from_slice(&live.recording()).unwrap();
    input.as_object_mut().unwrap().remove("map");
    input["ticks"] = json!(12);
    let mut generated = Replay::parse(&serde_json::to_vec(&input).unwrap()).unwrap();
    for _ in 0..12 {
        live.step().unwrap();
        generated.step().unwrap();
        assert_eq!(generated.state_hash(), live.state_hash());
    }
}
