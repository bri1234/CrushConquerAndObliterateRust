//! Integration cases for transport ownership, routes and save compatibility.
use cco_core::{
    Action::*, Difficulty, Event, Faction, Formation, Map, Product::*, Replay, Tile, UnitKind,
};

const AIRLIFT: &[u8] = include_bytes!("../../../fixtures/airlift.json");

/// Complete normal production on the chosen roster, leaving the glider on the pad.
fn trained(faction: Faction) -> Replay {
    let mut game = Replay::duel(Map::basin(), 9, [Difficulty::Normal; 2])
        .unwrap()
        .with_factions([faction, Faction::Series9])
        .unwrap();
    for (item, duration) in [(Converter, 15), (Factory, 20), (Glider, 20)] {
        game.issue(0, Purchase(item));
        for _ in 0..duration {
            game.step().unwrap();
        }
    }
    assert_eq!(game.world().unit_kind(3), Some(UnitKind::Glider));
    game
}

#[test]
fn passenger_crosses_water_and_unloads_after_restored_landing() {
    let mut r = Replay::parse(AIRLIFT).unwrap();
    for _ in 0..71 {
        r.step().unwrap();
    }
    let w = r.world();
    assert_eq!(w.tile(3), Some((11, 17)));
    assert!(w.tile(1).is_none());
    assert!(w.contacts(0).all(|c| c.id != 1));
    let flight = w.flight(0, 3).unwrap();
    assert!(flight.airborne() && flight.unloading());
    assert_eq!(flight.passenger_ids().collect::<Vec<_>>(), [1]);
    assert_eq!(flight.used(), 3);
    assert!(w.flight(1, 3).is_none());
    let mut copy = Replay::parse(AIRLIFT).unwrap();
    copy.restore(&r.snapshot()).unwrap();
    while let Some(events) = r.step() {
        assert_eq!(copy.step().unwrap(), events);
        assert_eq!(r.state_hash(), copy.state_hash());
        if r.world().tick() == 75 {
            assert!(events.contains(&Event::Unloaded(0, 1, 3, Tile(13, 16))));
        }
    }
    let w = r.world();
    assert_eq!(w.tile(1), Some((13, 16)));
    assert_eq!(w.tile(3), Some((14, 17)));
    assert_eq!(w.health(1), Some(10));
    assert_eq!(w.waypoints(0, 1).count(), 0);
    assert!(!w.flight(0, 3).unwrap().airborne());
    assert_eq!(w.flight(0, 3).unwrap().used(), 0);
    assert_eq!(r.state_hash(), 0x9956_4423_bdf4_819f);
}

#[test]
fn glider_commands_reject_foreign_units_and_replacement_cancels_unloading() {
    for faction in [Faction::Series9, Faction::Survivors, Faction::Mutants] {
        let mut r = trained(faction);
        for (p, action) in [
            (
                0,
                Board {
                    unit: 2,
                    carrier: 3,
                },
            ),
            (
                1,
                Board {
                    unit: 2,
                    carrier: 3,
                },
            ),
            (1, Unload { carrier: 3 }),
            (
                0,
                Board {
                    unit: 3,
                    carrier: 3,
                },
            ),
            (
                0,
                Board {
                    unit: 1,
                    carrier: 2,
                },
            ),
        ] {
            r.issue(p, action);
        }
        let events = r.step().unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Rejected { .. }))
                .count(),
            5
        );
        r.issue(
            0,
            Board {
                unit: 1,
                carrier: 3,
            },
        );
        for _ in 0..6 {
            r.step().unwrap();
        }
        assert_eq!(r.world().flight(0, 3).unwrap().used(), 3);
        let slots = r
            .world()
            .formation(0, &[3], Tile(14, 17), Formation::Compact);
        assert_eq!(slots, [(3, Tile(14, 17))]);
        r.march(0, &slots);
        r.issue(0, Unload { carrier: 3 });
        r.step().unwrap();
        assert!(r.world().flight(0, 3).unwrap().unloading());
        r.march(0, &[(3, Tile(8, 17))]);
        for _ in 0..6 {
            r.step().unwrap();
        }
        let flight = r.world().flight(0, 3).unwrap();
        assert!(!flight.unloading() && !flight.airborne());
        assert_eq!(flight.used(), 3);
    }
}

#[test]
fn waiting_unit_boards_only_after_touchdown() {
    let mut r = trained(Faction::Series9);
    r.march(0, &[(3, Tile(7, 12))]);
    r.issue(
        0,
        Board {
            unit: 1,
            carrier: 3,
        },
    );
    for _ in 0..3 {
        r.step().unwrap();
        assert!(r.world().tile(1).is_some());
        assert!(r.world().flight(0, 3).unwrap().airborne());
    }
    assert!(r.step().unwrap().contains(&Event::Boarded(0, 1, 3)));
    assert!(r.world().tile(1).is_none());
}
