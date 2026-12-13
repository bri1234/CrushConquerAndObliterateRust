//! Rectangular maps share a single coordinate system across all simulation phases.
use cco_core::{Action, Difficulty, Event, Fog, Formation, Map, Product, Replay, Tile};
use serde_json::json;

#[test]
fn footprints_and_navigation_respect_the_last_cell() {
    let doc = json!({"version":1,"rows":vec![".".repeat(255);255],"bases":[],
        "spawns":[{"owner":0,"at":[254,254]},{"owner":0,"at":[254,253]},{"owner":1,"at":[0,0]}]});
    let map = Map::parse(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut live = Replay::battlefield(map.clone(), 9).unwrap();
    let w = live.world();
    assert_eq!(w.fog(0, Tile(254, 254)), Fog::Visible);
    assert_eq!(w.fog(0, Tile(255, 254)), Fog::Unknown);
    assert!(w.can_place(Tile(247, 253), 2));
    assert!(!w.can_place(Tile(247, 254), 2));
    let slots = w.formation(0, &[1, 2], Tile(0, 1), Formation::Line);
    assert_eq!(slots.len(), 2);
    live.march(0, &slots);
    live.waypoint(0, &[(1, Tile(255, 1))]);
    assert!(
        live.step()
            .unwrap()
            .iter()
            .any(|e| matches!(e, Event::Rejected { .. }))
    );
    let mut other = Replay::battlefield(map, 9).unwrap();
    other.march(0, &slots);
    other.waypoint(0, &[(1, Tile(255, 1))]);
    other.restore(&live.snapshot()).unwrap();
    assert_eq!(other.state_hash(), live.state_hash());
}

#[test]
fn reject_empty_ragged_or_oversized_grids() {
    for rows in [
        vec![],
        vec![String::new()],
        vec!["..".into(), ".".into()],
        vec![".".repeat(256)],
        vec!["..".into(); 256],
    ] {
        let doc = json!({"version":1,"rows":rows,"bases":[],
            "spawns":[{"owner":0,"at":[0,0]},{"owner":1,"at":[1,0]}]});
        assert!(Map::parse(&serde_json::to_vec(&doc).unwrap()).is_err());
    }
    assert!(Map::rectangle(0, 17, 50).is_err());
}

#[test]
fn both_economies_work_on_long_and_wide_maps() {
    for [width, height] in [[18, 10], [38, 210], [180, 36], [255, 255]] {
        let map = Map::rectangle(83, width, height).unwrap();
        assert_eq!(map.dimensions(), [width, height]);
        assert_eq!(map, Map::parse(&map.document()).unwrap());
        let mut game = Replay::duel(map, 3, [Difficulty::Normal; 2]).unwrap();
        for p in 0..=1 {
            game.issue(p, Action::Purchase(Product::Converter));
        }
        for _ in 0..40 {
            game.step().unwrap();
        }
        for side in &game.world().skirmish().unwrap().sides {
            assert!(side.delivered > 0);
        }
    }
}
