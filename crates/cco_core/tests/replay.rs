//! Agreement between recorded input, live play, rewind and checkpoint reconstruction.
use cco_core::{Action, Error, Faction, Map, Product, REPLAY_VERSION, Replay, Tile};
use serde_json::{Value, json};

#[test]
fn live_and_reparsed_starts_agree_across_all_generations() {
    for data in [
        include_bytes!("../../../fixtures/crossing.json").as_slice(),
        include_bytes!("../../../fixtures/basin.json").as_slice(),
        include_bytes!("../../../fixtures/network.json").as_slice(),
        include_bytes!("../../../fixtures/relay.json").as_slice(),
        include_bytes!("../../../fixtures/industry.json").as_slice(),
    ] {
        let mut game = Replay::parse(data).unwrap();
        let initial = game.snapshot();
        for _ in 0..5 {
            game.step().unwrap();
        }
        let saved = game.snapshot();
        game.rewind();
        assert_eq!(game.snapshot(), initial);
        game.restore(&saved).unwrap();
        assert_eq!(game.snapshot(), saved);

        let live = game.into_live();
        let input: Value = serde_json::from_slice(&live.recording()).unwrap();
        assert_eq!(input["commands"], json!([]));
        assert_eq!(live.versions().0, REPLAY_VERSION);
        assert_eq!(live.world().tick(), 0);
        let reopened = Replay::parse(&live.recording()).unwrap();
        assert_eq!(live.snapshot(), reopened.snapshot());
    }
}

#[test]
fn live_insertion_preserves_existing_future_orders_and_seat_order() {
    let mut game = Replay::multiplayer(Map::basin(), 9)
        .unwrap()
        .with_factions([Faction::Relay, Faction::Series9])
        .unwrap();
    game.step().unwrap();
    game.stop(1, &[2]);
    game.rewind();
    game.issue(1, Action::Purchase(Product::Converter));
    game.issue(0, Action::Purchase(Product::Factory));
    game.march(0, &[(1, Tile(9, 11))]);
    game.stop(1, &[2]);

    let recording = game.recording();
    let data: Value = serde_json::from_slice(&recording).unwrap();
    let keys: Vec<_> = data["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| json!([c["tick"], c["player"], c["sequence"]]))
        .collect();
    assert_eq!(
        keys,
        [
            json!([0, 0, 0]),
            json!([0, 0, 1]),
            json!([0, 1, 0]),
            json!([0, 1, 1]),
            json!([1, 1, 0])
        ]
    );
    let mut copy = Replay::parse(&recording).unwrap();
    for _ in 0..2 {
        assert_eq!(game.step(), copy.step());
        assert_eq!(game.snapshot(), copy.snapshot());
    }
}

#[test]
fn failed_battle_restore_keeps_the_current_world_and_future_schedule() {
    let mut game = Replay::parse(include_bytes!("../../../fixtures/industry.json")).unwrap();
    for _ in 0..85 {
        game.step().unwrap();
    }
    let mut bad: Value = serde_json::from_slice(&game.snapshot()).unwrap();
    game.step().unwrap();
    let before = game.snapshot();
    let recording = game.recording();
    bad["world"]["battle"]["sides"][0]["credits"] = json!(9999);
    assert!(matches!(
        game.restore(&serde_json::to_vec(&bad).unwrap()),
        Err(Error::Checkpoint)
    ));
    bad["world"]["tick"] = json!(game.duration() + 1);
    assert!(matches!(
        game.restore(&serde_json::to_vec(&bad).unwrap()),
        Err(Error::Checkpoint)
    ));
    assert_eq!(game.snapshot(), before);
    assert_eq!(game.recording(), recording);
}
