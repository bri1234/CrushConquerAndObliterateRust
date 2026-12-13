//! Tests use only synthetic, independent terrain documents.
use cco_core::{
    Action, Difficulty, Map, Product, Replay, Terrain, Tile,
    landscape::{Kind, Landmark, Landscape, MapFile, Surface::*},
};

fn mark(kind: Kind, x: u32, y: u32) -> Landmark {
    Landmark {
        kind,
        at: [256 * x + 12, 256 * y + 96],
    }
}

#[test]
fn start_anchors_and_wells_survive_resolution_and_playback() {
    let markers = vec![
        mark(Kind::Start, 6, 6),
        mark(Kind::Start, 27, 17),
        mark(Kind::Start, 9, 10),
        mark(Kind::Oil, 3, 3),
        mark(Kind::Oil, 30, 20),
    ];
    let mut layout = Landscape::new(34, 24, vec![vec![Open; 34]; 24], markers.clone()).unwrap();
    for (x, surface) in [Road, Swamp, NoBuild, ShallowWater, MediumWater, CliffWest]
        .into_iter()
        .enumerate()
    {
        layout.paint(Tile(13 + x as u8, 12), surface).unwrap();
    }
    let bytes = layout.document();
    let map = layout.skirmish().unwrap();
    assert_eq!(map, MapFile::parse(&bytes).unwrap().into_battle().unwrap());
    assert_eq!(layout.document(), bytes);
    assert_eq!(map.landmarks(), markers);
    let camps = map.validate_duel().unwrap();
    assert_eq!([camps.home(0), camps.home(1)], [Tile(6, 6), Tile(27, 17)]);
    assert_eq!([camps.well(0), camps.well(1)], [Tile(3, 3), Tile(30, 20)]);
    assert_eq!(map, Map::parse(&map.document()).unwrap());
    let mut game = Replay::duel(map, 9, [Difficulty::Normal; 2]).unwrap();
    for x in 13..=18 {
        let t = Tile(x, 12);
        let source = layout.surface(t).unwrap();
        let m = game.world().map().unwrap();
        assert_eq!(m.terrain(t), Some(Terrain::Surface(source)));
        assert_eq!(m.passable(t), source.movement_mask() & 1 != 0);
        assert_eq!(game.world().can_place(t, 1), x == 13);
    }
    for p in 0..=1 {
        game.issue(p, Action::Purchase(Product::Converter));
    }
    for _ in 0..45 {
        game.step().unwrap();
    }
    let mut replay = Replay::parse(&game.completed_recording().unwrap()).unwrap();
    for _ in 0..25 {
        replay.step().unwrap();
    }
    let mut resumed = Replay::parse(&game.completed_recording().unwrap()).unwrap();
    resumed.restore(&replay.snapshot()).unwrap();
    while resumed.step().is_some() {}
    assert_eq!(resumed.state_hash(), game.state_hash());
    for side in &game.world().skirmish().unwrap().sides {
        assert!(side.delivered > 0);
    }
}

#[test]
fn campaign_terrain_without_landmarks_gets_two_wells_and_keeps_its_crossing() {
    let mut layout = Landscape::new(38, 60, vec![vec![Open; 38]; 60], vec![]).unwrap();
    for x in 0..38 {
        layout.paint(Tile(x, 27), DeepWater).unwrap();
    }
    layout.paint(Tile(17, 27), ShallowWater).unwrap();
    let m = layout.skirmish().unwrap();
    let d = m.validate_duel().unwrap();
    assert!(m.landmarks().is_empty());
    assert!(d.home(0).1 < 27 && d.home(1).1 > 27);
    for p in 0..=1 {
        assert_eq!(m.terrain(d.well(p)), Some(Terrain::Oil));
        assert_eq!(layout.surface(d.well(p)), Some(Open));
    }
    for x in 0..38 {
        assert_eq!(m.passable(Tile(x, 27)), x == 17);
    }
}

#[test]
fn reject_tiny_or_disconnected_layouts_without_carving_a_route() {
    for (w, h) in [(7, 200), (14, 18), (17, 10)] {
        let mut layout =
            Landscape::new(w, h, vec![vec![Open; w as usize]; h as usize], vec![]).unwrap();
        for y in 0..h {
            layout.paint(Tile(w / 2, y), DeepWater).unwrap();
        }
        assert!(layout.skirmish().is_err());
    }
}
