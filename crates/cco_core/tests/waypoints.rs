//! Orders retain the active leg, advance once per tick and remain replayable.
use cco_core::{Event, MAX_WAYPOINTS, Replay, Tile};

const DEMO: &[u8] = include_bytes!("../../../fixtures/waypoints.json");

#[test]
fn route_visits_each_stop_and_restores_mid_leg() {
    let mut game = Replay::parse(DEMO).unwrap();
    game.step().unwrap();
    assert_eq!(game.world().waypoints(0, 1).count(), 4);
    assert_eq!(game.world().waypoints(1, 1).count(), 0);
    let mut other = Replay::parse(DEMO).unwrap();
    other.restore(&game.snapshot()).unwrap();
    for (tick, at, left) in [
        (2, (11, 10), 3),
        (6, (11, 6), 2),
        (9, (14, 6), 1),
        (13, (14, 10), 0),
    ] {
        while game.world().tick() < tick {
            assert_eq!(game.step().unwrap(), other.step().unwrap());
            assert_eq!(game.state_hash(), other.state_hash());
        }
        assert_eq!(game.world().tile(1), Some(at));
        assert_eq!(game.world().waypoints(0, 1).count(), left);
    }
}

#[test]
fn overflow_invalid_targets_and_foreign_commands_do_not_replace_the_route() {
    let mut game = Replay::parse(DEMO).unwrap().into_live();
    game.waypoint(0, &[(1, Tile(11, 6)); MAX_WAYPOINTS]);
    game.waypoint(0, &[(1, Tile(4, 4)), (2, Tile(255, 0)), (5, Tile(1, 2))]);
    game.stop(0, &[5]);
    let events = game.step().unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Rejected { .. }))
            .count(),
        4
    );
    assert_eq!(
        game.world().waypoints(0, 1).collect::<Vec<_>>(),
        vec![Tile(11, 6); MAX_WAYPOINTS]
    );
    game.march(0, &[(1, Tile(14, 7))]);
    game.step().unwrap();
    assert_eq!(
        game.world().waypoints(0, 1).collect::<Vec<_>>(),
        [Tile(14, 7)]
    );
    let pos = game.world().tile(1);
    game.stop(0, &[1]);
    game.step().unwrap();
    assert_eq!(game.world().tile(1), pos);
    assert_eq!(game.world().waypoints(0, 1).count(), 0);
}

#[test]
fn blocked_leg_expires_before_the_next_leg_moves() {
    let mut game = Replay::parse(DEMO).unwrap().into_live();
    game.waypoint(0, &[(1, Tile(9, 11)), (1, Tile(10, 10))]);
    for _ in 0..13 {
        game.step().unwrap();
    }
    assert_eq!(game.world().tile(1), Some((9, 10)));
    assert_eq!(game.world().waypoints(0, 1).count(), 1);
    game.step().unwrap();
    let scout = game.world().contacts(0).find(|u| u.id == 1).unwrap();
    assert_eq!(scout.offset, [4, 0]);
    game.step().unwrap();
    assert_eq!(game.world().tile(1), Some((10, 10)));
}
