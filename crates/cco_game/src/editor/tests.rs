use super::*;
#[test]
fn layout_edit_preserves_landmarks_and_palette_changes_only_pixels() {
    use cco_core::landscape::{Kind, Landmark, Landscape};
    let path = std::env::temp_dir().join(format!(
        "cco-layout-edit-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut doc = Document::open(path.clone()).unwrap();
    let site = Landmark {
        kind: Kind::Oil,
        at: [20, 40],
    };
    let map = Landscape::new(38, 210, vec![vec![Surface::Open; 38]; 210], vec![site]).unwrap();
    doc.map = MapFile::Layout(map);
    doc.view = Document::fit(&doc.map);
    assert!(doc.tile(Vec2::new(0.1, 0.5)).is_none());
    assert_eq!(doc.tile(Vec2::splat(0.5)), Some(Tile(19, 105)));
    doc.sample = Some(Surface::CliffEast);
    doc.apply(Tile(37, 209), false);
    doc.save().unwrap();
    let loaded = Document::open(path.clone()).unwrap();
    assert_eq!(doc.map, loaded.map);
    let playable = loaded.map.clone().into_battle().unwrap();
    assert_eq!(playable.dimensions(), [38, 210]);
    assert!(playable.validate_duel().is_ok());
    let MapFile::Layout(m) = &loaded.map else {
        panic!()
    };
    assert_eq!(m.landmarks(), &[site]);
    assert_eq!(m.surface(Tile(37, 209)), Some(Surface::CliffEast));
    let before = m.document();
    let mut img = crate::field::image(480);
    landscape::raster(m, doc.view, None, &mut img);
    let terrain = img.data.clone();
    let mut keys = ButtonInput::default();
    keys.press(KeyCode::KeyP);
    doc.view.navigate(&keys, m.dimensions(), None);
    landscape::raster(m, doc.view, None, &mut img);
    assert_ne!(img.data, terrain);
    assert_eq!(before, m.document());
    assert_eq!(m.regions(1), [38 * 210 - 1]);
    keys.reset_all();
    keys.press(KeyCode::PageUp);
    doc.view
        .navigate(&keys, m.dimensions(), Some(Vec2::splat(0.5)));
    assert_eq!(doc.tile(Vec2::splat(0.5)), Some(Tile(19, 105)));
    fs::remove_file(path).unwrap();
}

#[test]
fn editor_file_roundtrip_and_external_change_detection() {
    let path = std::env::temp_dir().join(format!(
        "cco-edit-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut doc = Document::open(path.clone()).unwrap();
    doc.brush = 2;
    doc.apply(Tile(7, 3), false);
    doc.save().unwrap();
    let other = Document::open(path.clone()).unwrap();
    assert_eq!(doc.map, other.map);
    let MapFile::Battle(map) = other.map else {
        panic!()
    };
    let mut game =
        cco_core::Replay::duel(map.clone(), 9, [cco_core::Difficulty::Normal; 2]).unwrap();
    game.step().unwrap();
    assert_eq!(game.world().map(), Some(&map));
    fs::write(&path, b"changed outside the editor").unwrap();
    assert!(doc.save().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"changed outside the editor");
    fs::remove_file(path).unwrap();
}
