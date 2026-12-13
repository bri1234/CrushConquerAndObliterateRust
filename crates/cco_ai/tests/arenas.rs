//! Seeded terrain, route analysis and full economy regression checks.
use cco_ai::{Analysis, BOTS, Bot, league};
use cco_core::{
    Brush, Difficulty, Event, Faction, Map, Outcome, Product, Replay, SIDE, Terrain, Tile,
};
use std::collections::BTreeSet;

#[test]
fn mirrored_starts_and_connected_roads_across_seeds() {
    let mut starts = BTreeSet::new();
    let mut documents = BTreeSet::new();
    let mut widths = BTreeSet::new();
    for seed in (0..512).chain([u64::MAX, 1 << 63]) {
        let map = Map::arena(seed);
        let layout = map.validate_duel().unwrap();
        assert_eq!(map, Map::arena(seed));
        assert_eq!(map, Map::parse(&map.document()).unwrap());
        assert!(documents.insert(map.document()));
        starts.insert(layout.home(0).1);
        for y in 0..SIDE {
            for x in 0..SIDE {
                assert_eq!(
                    map.terrain(Tile(x, y)),
                    map.terrain(Tile(SIDE - 1 - x, SIDE - 1 - y))
                );
            }
        }
        let mut routes = vec![];
        for p in 0..=1 {
            let a = Analysis::scan(&map, p).unwrap();
            assert_eq!(a.pads, [true; 2]);
            assert_eq!(a.home, layout.home(p));
            assert_eq!(map.terrain(layout.well(p)), Some(Terrain::Oil));
            assert!(layout.exits(p).into_iter().all(|t| map.passable(t)));
            routes.push(a.distance);
            widths.insert(a.narrow);
        }
        assert_eq!(routes[0], routes[1]);
    }
    assert_eq!(starts.len(), 9);
    assert_eq!(widths.len(), 2);
}

#[test]
fn shifted_sites_reject_invalid_terrain_and_isolation() {
    let map = Map::arena(42);
    let layout = map.validate_duel().unwrap();
    assert_eq!(layout.home(0), Tile(4, 8));
    for t in layout.reserved(cco_core::MIRROR).into_iter().chain([
        layout.well(0),
        layout.well(1),
        layout.exits(0)[0],
        layout.exits(1)[0],
    ]) {
        let mut edited = map.clone();
        edited.edit(t, Brush::Paint(Terrain::Rock)).unwrap();
        assert!(edited.validate_duel().is_err());
    }
    let mut edited = map;
    for y in 0..SIDE {
        edited
            .edit(Tile(11, y), Brush::Paint(Terrain::Water))
            .unwrap();
    }
    assert!(Analysis::scan(&edited, 0).is_err());
}

#[test]
fn all_rosters_can_produce_and_attack_on_generated_maps() {
    for (i, blue) in Faction::ALL.into_iter().enumerate() {
        for (j, red) in Faction::ALL.into_iter().enumerate() {
            let seed = (4 * i + j) as u64;
            let map = Map::arena(seed);
            let log = league::matchup(
                &map,
                seed,
                [BOTS[i].into(), BOTS[j].into()],
                Difficulty::Normal,
                false,
                [blue, red],
            )
            .unwrap();
            assert!(log.result.delivered.into_iter().all(|n| n > 0));
            assert!(log.result.hq.into_iter().any(|hp| hp < 150), "seed {seed}");
            let mut replay = Replay::parse(&log.commands).unwrap();
            assert_eq!(replay.world().map(), Some(&map));
            let mut deployed = [false; 2];
            while let Some(events) = replay.step() {
                for e in events {
                    if let Event::Ready(p, item, at) = e {
                        let battle = replay.world().skirmish().unwrap();
                        let faction = battle.sides[p as usize].faction;
                        if let Some((site, _)) = battle.layout.foundation(p, faction, item) {
                            assert_eq!(at, site);
                        } else {
                            assert!(battle.layout.exits(p).contains(&at));
                            deployed[p as usize] = true;
                        }
                    }
                }
            }
            assert_eq!(deployed, [true; 2]);
            assert_eq!(format!("{:016x}", replay.state_hash()), log.result.hash);
        }
    }
}

#[test]
fn arena_fixture_resumes_during_a_delivery_and_finishes_at_the_shifted_hq() {
    let bytes = include_bytes!("../../../fixtures/arena42.json");
    let log = league::matchup(
        &Map::arena(42),
        42,
        [Bot::Neon.into(), Bot::Argon.into()],
        Difficulty::Normal,
        false,
        [Faction::Survivors, Faction::Mutants],
    )
    .unwrap();
    assert_eq!(
        log.commands,
        include_bytes!("../../../fixtures/v4-arena42.json").as_slice()
    );
    assert_eq!(log.result.hash, "ad39514318e16940");
    // Historical v3 recordings still use one step per tick.

    let mut game = Replay::parse(bytes).unwrap();
    for _ in 0..27 {
        game.step().unwrap();
    }
    let battle = game.world().skirmish().unwrap();
    assert!(battle.sides[0].built(Product::Converter));
    assert_eq!(battle.tanker(0), Some(Tile(2, 5)));
    let mut resumed = Replay::parse(bytes).unwrap();
    resumed.restore(&game.snapshot()).unwrap();
    let mut last = vec![];
    while let Some(events) = resumed.step() {
        last = events;
    }
    assert!(last.contains(&Event::Blast(Tile(4, 8))));
    assert!(last.contains(&Event::Finished(Outcome::Winner(1))));
    assert_eq!(resumed.world().tick(), 385);
    assert_eq!(resumed.state_hash(), 0x7d4c_6994_1823_8a72);
}
