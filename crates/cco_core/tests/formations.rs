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
    for _ in 0..16 {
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
