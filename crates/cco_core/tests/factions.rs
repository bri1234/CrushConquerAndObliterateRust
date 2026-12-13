//! Production, resource conservation and recording contracts for alternate factions.
use cco_core::{
    Action::*,
    Difficulty, Event,
    Faction::{self, *},
    Map,
    Product::*,
    Replay, Tile,
};

fn duel(pair: [Faction; 2]) -> Replay {
    Replay::duel(Map::basin(), 9, [Difficulty::Normal; 2])
        .unwrap()
        .with_factions(pair)
        .unwrap()
}

#[test]
fn relay_requires_works_credits_one_shipment_and_refunds_exactly() {
    let mut game = duel([Relay, Series9]);
    assert_eq!(game.world().health(1), Some(12));
    assert_eq!(game.world().health(2), Some(10));
    game.issue(0, Purchase(Converter));
    game.issue(0, Purchase(Factory));
    game.issue(0, Purchase(Factory));
    let events = game.step().unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Rejected { .. }))
            .count(),
        2
    );
    game.issue(0, Cancel);
    game.step().unwrap();
    assert_eq!(game.world().skirmish().unwrap().sides[0].credits(), 220);
    game.issue(0, Purchase(Factory));
    for _ in 0..18 {
        game.step().unwrap();
    }
    let side = &game.world().skirmish().unwrap().sides[0];
    assert!(side.built(cco_core::Product::Factory) && side.blocked(Scout).is_none());
    assert!(side.blocked(Striker).is_some());
    game.issue(0, Purchase(Converter));
    for _ in 0..12 {
        game.step().unwrap();
    }
    let side = &game.world().skirmish().unwrap().sides[0];
    assert!(side.built(cco_core::Product::Converter) && side.blocked(Striker).is_none());
    game.issue(0, Purchase(Striker));
    for _ in 0..20 {
        game.step().unwrap();
    }
    assert_eq!(game.world().health(3), Some(22));
    let side = &game.world().skirmish().unwrap().sides[0];
    assert_eq!(
        (side.stock, side.delivered, side.cargo, side.credits()),
        (2368, 32, 0, 53)
    );
}

#[test]
fn compact_pumps_free_three_cells_each_but_keep_tanker_lanes() {
    for pair in [[Relay, Series9], [Series9, Relay], [Relay, Relay]] {
        let game = duel(pair);
        let reserved = game.world().skirmish().unwrap().reserved();
        let mut unique = reserved.clone();
        unique.sort_by_key(|t| (t.0, t.1));
        unique.dedup();
        assert_eq!(unique.len(), reserved.len());
        assert_eq!(
            reserved.len(),
            22 - 3 * pair.iter().filter(|&&f| f == Relay).count()
        );
        for (seat, (pump, free, lane)) in [
            (Tile(5, 8), Tile(6, 7), Tile(4, 8)),
            (Tile(18, 15), Tile(17, 16), Tile(19, 15)),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(!game.world().can_place(pump, 1));
            assert!(!game.world().can_place(lane, 1));
            assert_eq!(game.world().can_place(free, 1), pair[seat] == Relay);
        }
    }
}

#[test]
fn relay_recycles_each_lost_robot_once_with_completed_works() {
    let mut game = duel([Relay, Relay]);
    for seat in 0..2 {
        game.issue(seat, Purchase(Factory));
    }
    for _ in 0..18 {
        game.step().unwrap();
    }
    // Stop within sight of one another, rather than passing on separate routes.
    game.direct(0, &[1], Tile(11, 11));
    game.direct(1, &[2], Tile(12, 12));
    for _ in 0..60 {
        game.step().unwrap();
    }
    assert_eq!(game.world().health(1), None);
    assert_eq!(game.world().health(2), None);
    for side in &game.world().skirmish().unwrap().sides {
        assert_eq!(side.credits(), 145);
        assert_eq!(side.delivered, 0);
    }
}

#[test]
fn faction_pair_is_bound_to_recording_snapshot_and_restart() {
    let bytes = include_bytes!("../../../fixtures/relay.json");
    let mut replay = Replay::parse(bytes).unwrap();
    assert_eq!(replay.versions(), (3, 3, Some(2)));
    for _ in 0..80 {
        replay.step().unwrap();
    }
    let snap = replay.snapshot();
    let mut restored = Replay::parse(bytes).unwrap();
    restored.restore(&snap).unwrap();
    while restored.step().is_some() {}
    assert_eq!(restored.state_hash(), 0xbc55_c0a9_8df4_c0ea);
    let initial = restored.into_live();
    assert_eq!(initial.world().tick(), 0);
    assert_eq!(initial.state_hash(), duel([Relay, Series9]).state_hash());
    let mut doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["factions"] = serde_json::json!(["series9", "relay"]);
    let mut swapped = Replay::parse(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(swapped.restore(&snap).is_err());
    for bad in [
        serde_json::json!(["unknown", "relay"]),
        serde_json::json!(["series9"]),
        serde_json::Value::Null,
    ] {
        doc["factions"] = bad;
        assert!(Replay::parse(&serde_json::to_vec(&doc).unwrap()).is_err());
    }
    doc["factions"] = serde_json::json!(["relay", "relay"]);
    doc["version"] = 2.into();
    doc["ruleset"] = 1.into();
    assert!(Replay::parse(&serde_json::to_vec(&doc).unwrap()).is_err());
}

/// The placeholder factions share rules but keep independent recording identities.
#[test]
fn placeholder_seats_are_distinct_even_with_identical_gameplay() {
    let pair = [
        Faction::parse("survivors").unwrap(),
        Faction::parse("mutants").unwrap(),
    ];
    assert_eq!(pair, [Survivors, Mutants]);
    let mut game = duel(pair);
    assert_ne!(game.state_hash(), duel([Mutants, Survivors]).state_hash());
    for seat in 0..=1 {
        game.issue(seat, Purchase(Converter));
    }
    game.step().unwrap();
    let bytes = game.completed_recording().unwrap();
    let mut replay = Replay::parse(&bytes).unwrap();
    replay.step().unwrap();
    assert_eq!(game.state_hash(), replay.state_hash());
    let sides = &replay.world().skirmish().unwrap().sides;
    assert_eq!(sides.each_ref().map(|side| side.faction), pair);
    assert_eq!(sides.each_ref().map(|side| side.credits()), [160; 2]);
}
