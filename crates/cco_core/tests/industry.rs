//! Expanded roster, prerequisites and deployment.
use cco_core::{Action, Difficulty, Event, Faction, Map, Product::*, Replay, Tile, UnitKind};

const INDUSTRY: &[u8] = include_bytes!("../../../fixtures/industry.json");

#[test]
fn separate_factory_exits_survive_construction_checkpoint() {
    let mut game = Replay::parse(INDUSTRY).unwrap();
    for _ in 0..85 {
        game.step().unwrap();
    }
    let mut saved = Replay::parse(INDUSTRY).unwrap();
    saved.restore(&game.snapshot()).unwrap();
    let side = &game.world().skirmish().unwrap().sides[0];
    assert!(side.built(Lab) && !side.built(MacroFactory));
    assert!(side.blocked(Bulwark).is_some());
    while let Some(events) = game.step() {
        assert_eq!(saved.step().unwrap(), events);
    }
    let w = game.world();
    assert_eq!(w.unit_kind(3), Some(UnitKind::Seeder));
    assert_eq!(w.tile(3), Some((8, 14)));
    assert_eq!(w.unit_kind(4), Some(UnitKind::Bulwark));
    assert_eq!(w.tile(4), Some((4, 13)));
    assert_eq!(w.unit_kind(5), Some(UnitKind::Radiator));
    assert_eq!(w.tile(5), Some((4, 14)));
    assert_eq!(game.state_hash(), 0x6e7b_5ba0_3418_c5ef);
    assert_eq!(saved.state_hash(), game.state_hash());
}

#[test]
fn prerequisites_refunds_and_relay_exclusion_apply_before_payment() {
    let mut game = Replay::duel(Map::basin(), 9, [Difficulty::Normal; 2])
        .unwrap()
        .with_factions([Faction::Mutants, Faction::Relay])
        .unwrap();
    for product in [Lab, MacroFactory, Seeder, Bulwark, Radiator] {
        for seat in 0..=1 {
            game.issue(seat, Action::Purchase(product));
        }
        let events = game.step().unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Rejected { .. }))
                .count(),
            2
        );
    }
    game.issue(0, Action::Purchase(Converter));
    for _ in 0..15 {
        game.step().unwrap();
    }
    let at = Tile(3, 6);
    game.issue(0, Action::Place(Lab, at));
    game.step().unwrap();
    assert!(!game.world().can_place(at, 2));
    game.issue(0, Action::Cancel);
    game.step().unwrap();
    assert!(game.world().can_place(at, 2));
    let sides = &game.world().skirmish().unwrap().sides;
    assert_eq!(sides[0].credits(), 160);
    assert_eq!(sides[1].credits(), 220);
}
