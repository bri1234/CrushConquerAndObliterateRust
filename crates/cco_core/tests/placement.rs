//! Manual construction, rollback, connectivity and playback.
use cco_core::{Action::*, Difficulty, Event, Faction, Map, Product::*, Replay, Tile};

fn duel() -> Replay {
    Replay::duel(Map::basin(), 9, [Difficulty::Normal; 2]).unwrap()
}

#[test]
fn illegal_sites_and_cancelled_orders_do_not_change_economy() {
    let mut r = duel();
    for a in [
        Place(Factory, Tile(8, 12)),
        Place(Scout, Tile(8, 12)),
        Place(Converter, Tile(3, 10)),
        Place(Converter, Tile(7, 11)),
        Place(Converter, Tile(255, 255)),
        Place(Converter, Tile(12, 5)),
        Place(Converter, Tile(18, 10)),
    ] {
        r.issue(0, a);
        assert!(matches!(&r.step().unwrap()[..], [Event::Rejected { .. }]));
    }
    assert_eq!(r.world().skirmish().unwrap().sides[0].credits(), 240);
    let at = Tile(3, 6);
    let before = r.world().skirmish().unwrap().reserved();
    r.issue(0, Place(Converter, at));
    r.step().unwrap();
    assert!(!r.world().can_place(at, 1));
    r.issue(0, Cancel);
    r.step().unwrap();
    let b = r.world().skirmish().unwrap();
    assert_eq!(b.reserved(), before);
    assert_eq!(b.sides[0].credits(), 240);
    assert!(r.world().can_place(at, 2));
}

#[test]
fn both_seats_relocate_supply_and_train_from_the_new_factory() {
    let mut r = duel();
    let converters = [Tile(3, 6), Tile(19, 16)];
    let factories = [Tile(8, 12), Tile(14, 10)];
    for p in 0..=1 {
        let t = converters[p as usize];
        r.world().plan_site(p, Converter, t).unwrap();
        r.issue(p, Place(Converter, t));
    }
    for _ in 0..15 {
        r.step().unwrap();
    }
    for p in 0..=1 {
        let t = factories[p as usize];
        r.world().plan_site(p, Factory, t).unwrap();
        r.issue(p, Place(Factory, t));
    }
    for _ in 0..20 {
        r.step().unwrap();
    }
    for p in 0..=1 {
        r.issue(p, Purchase(Scout));
    }
    let mut restored = Replay::parse(&r.recording()).unwrap();
    restored.restore(&r.snapshot()).unwrap();
    let mut deployed = [false; 2];
    for _ in 0..64 {
        let events = r.step().unwrap();
        assert_eq!(restored.step().unwrap(), events);
        let b = r.world().skirmish().unwrap();
        for p in 0..=1 {
            let s = &b.sides[p as usize];
            assert_eq!(b.foundation(p, Factory).unwrap().0, factories[p as usize]);
            assert!(
                s.building(Converter)
                    .unwrap()
                    .site()
                    .lane
                    .contains(&b.tanker(p).unwrap())
            );
            assert_eq!(s.stock + s.cargo + s.delivered, 2400);
        }
        for e in events {
            if let Event::Ready(p, Scout, t) = e {
                assert!(b.exits(p).contains(&t));
                assert!(!b.reserved().contains(&t));
                deployed[p as usize] = true;
            }
        }
    }
    assert_eq!(deployed, [true; 2]);
    assert!(
        r.world()
            .skirmish()
            .unwrap()
            .sides
            .iter()
            .all(|s| s.delivered >= 80)
    );
    let mut replay = Replay::parse(&r.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(r.state_hash(), replay.state_hash());
}

#[test]
fn compact_pump_and_edge_factory_have_bounded_footprints() {
    let mut r = duel()
        .with_factions([Faction::Relay, Faction::Mutants])
        .unwrap();
    r.issue(0, Place(Factory, Tile(0, 10)));
    for _ in 0..18 {
        r.step().unwrap();
    }
    let b = r.world().skirmish().unwrap();
    assert!(b.sides[0].built(cco_core::Product::Factory));
    assert!(b.exits(0).iter().all(|t| t.0 < 24 && t.1 < 24));
    r.issue(0, Place(Converter, Tile(3, 7)));
    for _ in 0..12 {
        r.step().unwrap();
    }
    let b = r.world().skirmish().unwrap();
    assert_eq!(b.foundation(0, Converter), Some((Tile(3, 7), 1)));
    assert!(b.sides[0].built(cco_core::Product::Converter));
}

#[test]
fn preview_errors_distinguish_bad_coordinates_from_unmet_requirements() {
    use cco_core::PlacementError;
    let r = duel();
    let w = r.world();
    assert_eq!(
        w.plan_site(2, Converter, Tile(3, 6)),
        Err(PlacementError::UnknownSeat)
    );
    assert_eq!(
        w.plan_site(0, Converter, Tile(23, 23)),
        Err(PlacementError::InvalidFootprint)
    );
    assert_eq!(
        w.plan_site(0, Factory, Tile(8, 12)),
        Err(PlacementError::Unavailable(
            cco_core::ProductionBlockReason::MissingPrerequisite(Converter)
        ))
    );
    assert_eq!(
        w.plan_site(0, Converter, Tile(3, 10)),
        Err(PlacementError::Blocked)
    );
}
