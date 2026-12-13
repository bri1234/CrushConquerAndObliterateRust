//! Advanced production gates, bonuses and deterministic deployment.
use cco_core::{Action::*, Difficulty, Event, Faction, Map, Product::*, Replay, Tile};

const DEMO: &[u8] = include_bytes!("../../../fixtures/series9.json");

#[test]
fn advanced_production_and_checkpoint_preserve_roles() {
    let mut r = Replay::parse(DEMO).unwrap();
    while r.world().tick() < 49 {
        assert!(
            !r.step()
                .unwrap()
                .iter()
                .any(|e| matches!(e, Event::Rejected { .. }))
        );
    }
    let side = &r.world().skirmish().unwrap().sides[0];
    assert!(!side.built(Turbine));
    assert_eq!(side.duration(Reaper), 22);
    assert!(side.blocked(Reaper).is_some());
    r.step().unwrap();
    let side = &r.world().skirmish().unwrap().sides[0];
    assert!(side.built(Turbine));
    assert_eq!(side.duration(Reaper), 18);
    assert_eq!(side.duration(Depot), 20);
    assert!(side.blocked(SysTech).is_some());
    while r.world().tick() < 153 {
        r.step().unwrap();
    }
    let mut restored = Replay::parse(DEMO).unwrap();
    restored.restore(&r.snapshot()).unwrap();
    while let Some(events) = r.step() {
        assert_eq!(restored.step().unwrap(), events);
    }
    let world = restored.world();
    let battle = world.skirmish().unwrap();
    assert!(battle.sides[0].built(Depot));
    assert_eq!(battle.unit_product(3), SysTech);
    assert_eq!(battle.unit_product(4), Reaper);
    assert_eq!((world.health(3), world.health(4)), (Some(12), Some(32)));
    assert_eq!(world.tile(4), Some((9, 13)));
    assert_eq!(restored.state_hash(), r.state_hash());
    assert_eq!(r.state_hash(), 0xd640_7ed3_4507_9ef7);
}

#[test]
fn extra_sites_require_a_position_and_can_be_refunded() {
    for faction in [Faction::Series9, Faction::Survivors, Faction::Mutants] {
        let mut r = Replay::duel(Map::basin(), 9, [Difficulty::Normal; 2])
            .unwrap()
            .with_factions([faction, Faction::Relay])
            .unwrap();
        let relay = &r.world().skirmish().unwrap().sides[1];
        for item in [Turbine, Depot, Reaper, SysTech] {
            assert_eq!(relay.blocked(item), Some("Unavailable for Relay"));
        }
        let at = Tile(7, 9);
        assert!(r.world().plan_site(0, Turbine, at).is_err());
        r.issue(0, Purchase(Converter));
        for _ in 0..15 {
            r.step().unwrap();
        }
        r.issue(0, Purchase(Turbine));
        assert!(matches!(&r.step().unwrap()[..], [Event::Rejected { .. }]));
        r.issue(0, Place(Turbine, at));
        r.step().unwrap();
        assert!(r.world().skirmish().unwrap().reserved().contains(&at));
        r.issue(0, Cancel);
        r.step().unwrap();
        let b = r.world().skirmish().unwrap();
        assert!(!b.reserved().contains(&at));
        assert!(!b.sides[0].built(Turbine));
        assert_eq!(b.sides[0].credits, 160);
    }
}
