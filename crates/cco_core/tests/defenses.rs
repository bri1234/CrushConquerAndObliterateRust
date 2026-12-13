//! Repeatable sites, cancellation, visibility, combat and restore.
use cco_core::{Action::*, Difficulty, Event, Fog, Map, Product::*, Replay, Tile};

fn base() -> Replay {
    let mut r = Replay::duel(Map::basin(), 9, [Difficulty::Normal; 2]).unwrap();
    r.issue(0, Purchase(Converter));
    for _ in 0..15 {
        r.step().unwrap();
    }
    r
}

#[test]
fn cancel_removes_only_the_newest_site_even_after_an_older_wall_finishes() {
    let mut r = base();
    let [a, b, c] = [Tile(8, 9), Tile(8, 10), Tile(8, 11)];
    for at in [a, b, c] {
        r.issue(0, Place(Wall, at));
    }
    for _ in 0..4 {
        r.step().unwrap();
    }
    let side = &r.world().skirmish().unwrap().sides[0];
    assert!(side.built(Wall));
    assert_eq!(side.credits(), 115);
    assert_eq!(side.queue.len(), 2);
    r.issue(0, Cancel);
    r.step().unwrap();
    let side = &r.world().skirmish().unwrap().sides[0];
    assert_eq!(side.credits(), 130);
    assert_eq!(side.queue.len(), 1);
    assert_eq!(
        side.buildings()
            .filter(|v| v.product() == Wall)
            .map(|v| (v.site().at, v.health()))
            .collect::<Vec<_>>(),
        [(a, Some(32)), (b, None)]
    );
    for t in [a, b, Tile(3, 8), Tile(6, 14), Tile(7, 11)] {
        assert!(r.world().plan_site(0, Wall, t).is_err());
    }
    assert!(r.world().plan_site(0, Wall, c).is_ok());
    let mut restored = Replay::parse(&r.recording()).unwrap();
    restored.restore(&r.snapshot()).unwrap();
    for _ in 0..3 {
        restored.step().unwrap();
    }
    assert_eq!(
        restored.world().skirmish().unwrap().sides[0]
            .buildings()
            .filter(|v| v.product() == Wall && v.health() == Some(32))
            .count(),
        2
    );
}

#[test]
fn tower_sight_partial_damage_and_final_pulse_replay_exactly() {
    let fixture = include_bytes!("../../../fixtures/defenses.json");
    let mut r = Replay::parse(fixture).unwrap();
    for _ in 0..172 {
        r.step().unwrap();
    }
    let far = Tile(7, 18);
    assert_ne!(r.world().fog(0, far), Fog::Visible);
    r.step().unwrap();
    assert_eq!(r.world().fog(0, far), Fog::Visible);
    while r.world().tick() < 195 {
        r.step().unwrap();
    }
    let wall = r.world().skirmish().unwrap().sides[0]
        .buildings()
        .find(|b| b.site().at == Tile(8, 11))
        .unwrap();
    assert_eq!(wall.health(), Some(30));
    assert_eq!(r.world().health(2), Some(7));
    let mut copy = Replay::parse(fixture).unwrap();
    copy.restore(&r.snapshot()).unwrap();
    let mut events = vec![];
    while let Some(step) = r.step() {
        assert_eq!(copy.step().unwrap(), step);
        events.extend(step);
    }
    assert!(events.contains(&Event::Destroyed(2)));
    assert!(events.contains(&Event::Impact(Tile(7, 9), Tile(9, 11))));
    assert_eq!(r.state_hash(), 0xd72f_62c6_bebf_e65f);
    assert_eq!(copy.state_hash(), r.state_hash());
}
