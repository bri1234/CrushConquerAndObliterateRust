//! Group planning, congestion, collision and replay regression cases.
use cco_core::{Formation, Map, Replay, Tile};
use serde_json::json;

/// One narrow lane or an open practice field with a distant opponent.
fn drill(narrow: bool) -> Replay {
    let mut rows = vec![
        if narrow {
            "#".repeat(24)
        } else {
            ".".repeat(24)
        };
        24
    ];
    rows[10] = ".".repeat(24);
    let doc = json!({"version":1,"rows":rows,"bases":[],"spawns":[
        {"owner":0,"at":[1,10]},{"owner":0,"at":[2,10]},
        {"owner":0,"at":[3,10]},{"owner":1,"at":[22,10]}]});
    Replay::battlefield(Map::parse(&serde_json::to_vec(&doc).unwrap()).unwrap(), 17).unwrap()
}

#[test]
fn line_column_and_compact_assign_unique_owned_slots() {
    let r = drill(false);
    for shape in [Formation::Compact, Formation::Line, Formation::Column] {
        let plan = |ids: &[u32]| r.world().formation(0, ids, Tile(13, 10), shape);
        let slots = plan(&[3, 4, 0, 1, 1, 2]);
        assert_eq!(slots, plan(&[1, 2, 3]));
        assert_eq!(slots.len(), 3);
        for (i, &(_, t)) in slots.iter().enumerate() {
            assert!(!slots[..i].iter().any(|&(_, u)| u == t));
            match shape {
                Formation::Line => assert_eq!(t.1, 10),
                Formation::Column => assert_eq!(t.0, 13),
                Formation::Compact => assert!(t.0.abs_diff(13) <= 1 && t.1.abs_diff(10) <= 1),
            }
        }
    }
}

#[test]
fn a_moving_blocker_does_not_cancel_the_followers_order() {
    let mut r = drill(true);
    let slots = r
        .world()
        .formation(0, &[1, 2, 3], Tile(13, 9), Formation::Line);
    assert_eq!(
        slots,
        [(1, Tile(12, 10)), (2, Tile(13, 10)), (3, Tile(14, 10))]
    );
    r.march(0, &slots);
    r.step().unwrap();
    assert_eq!(r.world().tile(1), Some((1, 10)));
    let mut saved = Replay::parse(&r.recording()).unwrap();
    saved.restore(&r.snapshot()).unwrap();
    for _ in 0..30 {
        r.step().unwrap();
        saved.step().unwrap();
        let positions = [1, 2, 3].map(|id| r.world().tile(id).unwrap().0);
        assert!(positions[0] < positions[1] && positions[1] < positions[2]);
        assert_eq!(r.state_hash(), saved.state_hash());
    }
    for (id, Tile(x, y)) in slots {
        assert_eq!(r.world().tile(id), Some((x, y)));
    }
    let mut replay = Replay::parse(&r.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(r.state_hash(), replay.state_hash());
}

/// Golden sequence from M14, before region and queue reuse. Rotation, blocked
/// targets and both players exercise the deterministic tie breakers.
#[test]
fn generated_orders_match_the_reference_planner() {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for seed in 0..64 {
        let replay = Replay::battlefield(Map::generate(seed), seed).unwrap();
        let world = replay.world();
        for player in 0..=1 {
            let ids: Vec<_> = world.contacts(player).map(|u| u.id).collect();
            for shape in [Formation::Compact, Formation::Line, Formation::Column] {
                let center = Tile((seed % 24) as u8, (seed * 7 % 24) as u8);
                let slots = world.formation(player, &ids, center, shape);
                digest.update(serde_json::to_vec(&slots).unwrap());
            }
        }
    }
    assert_eq!(
        format!("{:x}", digest.finalize()),
        "6881db2df3b8c32e460350abc21ea12f37d031f10bf3339831360dee3061ad30"
    );
}

#[test]
fn separate_regions_never_exchange_slots() {
    let rows = vec!["............#..........."; 24];
    let map = json!({"version":1,"rows":rows,"bases":[],"spawns":[
        {"owner":0,"at":[1,10]},{"owner":0,"at":[22,10]},
        {"owner":0,"at":[2,9]},{"owner":1,"at":[23,23]}]});
    let replay =
        Replay::battlefield(Map::parse(&serde_json::to_vec(&map).unwrap()).unwrap(), 9).unwrap();
    for shape in [Formation::Compact, Formation::Line, Formation::Column] {
        let slots = replay.world().formation(0, &[1, 2, 3], Tile(19, 4), shape);
        assert_eq!(slots.len(), 3);
        for (id, tile) in slots {
            assert_eq!(tile.0 > 12, id == 2);
            assert_ne!(tile.0, 12);
        }
    }
}

/// Single-unit commands bypass region sorting, with the same fallback rules.
#[test]
fn single_order_handles_blocked_and_occupied_destinations() {
    let r = drill(true);
    let go = |target| r.world().formation(0, &[3, 3], target, Formation::Compact);
    assert_eq!(go(Tile(13, 10)), [(3, Tile(13, 10))]);
    assert_eq!(go(Tile(13, 9)), [(3, Tile(13, 10))]);
    assert_eq!(go(Tile(2, 10)), [(3, Tile(3, 10))]);
}

#[test]
fn stops_and_redirects_honor_a_committed_crossing_after_restore() {
    let mut r = drill(false);
    r.march(0, &[(3, Tile(6, 10))]);
    r.step().unwrap();
    let w = r.world();
    assert_eq!(w.contacts(0).find(|u| u.id == 3).unwrap().offset, [4, 0]);
    assert!(!w.can_place(Tile(3, 10), 1));
    assert!(!w.can_place(Tile(4, 10), 1));
    let mut saved = Replay::parse(&r.recording()).unwrap();
    saved.restore(&r.snapshot()).unwrap();
    saved.stop(0, &[3]);
    r.march(0, &[(3, Tile(3, 10))]);
    for game in [&mut saved, &mut r] {
        game.step().unwrap();
        assert_eq!(game.world().tile(3), Some((4, 10)));
        assert!(game.world().can_place(Tile(3, 10), 1));
        game.step().unwrap();
        game.step().unwrap();
    }
    assert_eq!(saved.world().tile(3), Some((4, 10)));
    assert_eq!(r.world().tile(3), Some((3, 10)));
}

#[test]
fn vehicles_cannot_exchange_places_in_a_lane() {
    let mut r = drill(true);
    r.march(0, &[(1, Tile(2, 10)), (2, Tile(1, 10))]);
    for _ in 0..14 {
        r.step().unwrap();
        assert_eq!(r.world().tile(1), Some((1, 10)));
        assert_eq!(r.world().tile(2), Some((2, 10)));
    }
}
