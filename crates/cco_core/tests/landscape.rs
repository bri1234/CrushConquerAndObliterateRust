//! Version dispatch, rectangular indexing and terrain connectivity.
use cco_core::{
    Map, Tile,
    landscape::{Kind, Landmark, Landscape, MapFile, Surface::*},
};

#[test]
fn separate_regions_do_not_wrap_between_rows() {
    let mut m = Landscape::new(
        4,
        2,
        vec![
            vec![Open, Open, DeepWater, Road],
            vec![Open, CliffWest, MediumWater, Impassable],
        ],
        vec![],
    )
    .unwrap();
    assert_eq!(m.regions(1), [3, 1]);
    assert_eq!(m.regions(2), [5]);
    assert_eq!(m.regions(4), [3, 1]);
    assert_eq!(m.surface(Tile(4, 0)), None);
    let unchanged = m.clone();
    assert!(m.paint(Tile(0, 2), Road).is_err());
    assert_eq!(m, unchanged);
    m.paint(Tile(2, 0), DownhillRoadNorth).unwrap();
    assert_eq!(m.regions(1), [5]);
}

#[test]
fn version_two_rejects_malformed_dimensions_unknown_fields_and_art_references() {
    assert!(Landscape::new(0, 1, vec![vec![]], vec![]).is_err());
    assert!(Landscape::new(2, 1, vec![vec![Open]], vec![]).is_err());
    assert!(
        Landscape::new(
            1,
            1,
            vec![vec![Open]],
            vec![Landmark {
                kind: Kind::Start,
                at: [256, 0]
            }]
        )
        .is_err()
    );
    let json = Landscape::new(1, 1, vec![vec![Open]], vec![])
        .unwrap()
        .document();
    for (field, value) in [
        ("version", serde_json::json!(3)),
        ("rows", serde_json::json!([["missing"]])),
        ("texture", serde_json::json!("old.png")),
    ] {
        let mut v: serde_json::Value = serde_json::from_slice(&json).unwrap();
        v[field] = value;
        assert!(MapFile::parse(&serde_json::to_vec(&v).unwrap()).is_err());
    }
    let old = Map::basin();
    assert_eq!(
        MapFile::parse(&old.document()).unwrap(),
        MapFile::Battle(old)
    );
    assert!(Map::parse(&json).is_err());
}
