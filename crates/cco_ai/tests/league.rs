//! Controller, recording and training contracts.
use cco_ai::{Analysis, Bot, Commander, LEVELS, Profile, league};
use cco_core::{Action, Brush, Difficulty, Event, Map, Product, Replay, Terrain, Tile};

#[test]
fn neon_opening_matches_shared_milestones_of_recording_20730123() {
    // Projected C# player 2 events: ordered converter, operational converter,
    // ordered the first production factory. See docs/ai.md for the original ticks.
    let map = Map::basin();
    let mut game = Replay::duel(map.clone(), 20730123, [Difficulty::Normal; 2]).unwrap();
    let mut neon = Commander::new(&map, 20730123, 1, Bot::Neon.into()).unwrap();
    let mut milestones = vec![];
    for _ in 0..20 {
        neon.think(&mut game);
        for event in game.step().unwrap() {
            match event {
                Event::Ordered(1, Product::Converter) => {
                    milestones.push(("converter", game.world().tick()))
                }
                Event::Ready(1, Product::Converter, _) => {
                    milestones.push(("online", game.world().tick()))
                }
                Event::Ordered(1, Product::Factory) => {
                    milestones.push(("factory", game.world().tick()))
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        milestones,
        [("converter", 1), ("online", 15), ("factory", 16)]
    );
}

#[test]
fn seed_and_replay_survive_serialization_and_restore() {
    let map = Map::basin();
    let log = league::play(
        &map,
        9,
        [Bot::Neon.into(), Bot::Argon.into()],
        Difficulty::High,
        true,
    )
    .unwrap();
    assert!(log.decisions.iter().any(|d| d.maneuver == "assault"));
    let mut a = Replay::parse(&log.commands).unwrap();
    let mut b = Replay::parse(&log.commands).unwrap();
    for _ in 0..40 {
        a.step().unwrap();
    }
    b.restore(&a.snapshot()).unwrap();
    while a.step().is_some() {
        b.step().unwrap();
    }
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(log.result.hash, format!("{:016x}", b.state_hash()));
    assert_eq!(log.result.ticks, b.world().tick());
}

#[test]
fn paired_tournament_is_repeatable() {
    let run = || league::tournament(&Map::basin(), 42, 1, Difficulty::Normal).unwrap();
    let rows = run();
    assert_eq!(rows.len(), 12);
    assert_eq!(rows, run());
    for r in &rows {
        assert!(rows.iter().any(|q| q.bots == [r.bots[1], r.bots[0]]));
    }
}

#[test]
fn difficulty_changes_time_and_cost_and_refunds_exactly() {
    for level in LEVELS {
        let mut r = Replay::duel(Map::basin(), 1, [Difficulty::Normal, level]).unwrap();
        r.issue(1, Action::Purchase(Product::Converter));
        r.step().unwrap();
        let s = &r.world().skirmish().unwrap().sides[1];
        let (_, cost, time) = level.settings();
        assert_eq!(s.credits(), 240 - (80 * cost).div_ceil(100));
        assert_eq!(
            s.queue.front().unwrap().remaining + 1,
            (15 * time).div_ceil(100)
        );
        r.issue(1, Action::Cancel);
        r.step().unwrap();
        assert_eq!(r.world().skirmish().unwrap().sides[1].credits(), 240);
    }
}

#[test]
fn map_roundtrip_rejects_bad_sites_and_isolated_approaches() {
    let mut map = Map::basin();
    let initial = map.clone();
    assert!(map.edit(Tile(4, 11), Brush::Paint(Terrain::Rock)).is_err());
    assert_eq!(map, initial);
    map.edit(Tile(8, 3), Brush::Paint(Terrain::Oil)).unwrap();
    let loaded = Map::parse(&map.document()).unwrap();
    assert_eq!(map, loaded);
    let mut r = Replay::battlefield(loaded, 9).unwrap();
    r.step().unwrap();
    assert_eq!(r.world().map(), Some(&map));
    for y in 0..24 {
        map.edit(Tile(11, y), Brush::Paint(Terrain::Water)).unwrap();
    }
    assert!(Analysis::scan(&map, 0).is_err());
    map.edit(Tile(5, 7), Brush::Paint(Terrain::Rock)).unwrap();
    assert!(map.validate_duel().is_err());
    let invalid = Profile {
        wave: 0,
        ..Bot::Neon.into()
    };
    assert!(invalid.validate().is_err());
}
