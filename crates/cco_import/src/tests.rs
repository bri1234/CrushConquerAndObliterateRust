//! Synthetic containers with no art or proprietary test data.
use super::{container::unpack, convert::convert, run};
use cco_core::{
    Tile,
    landscape::{Kind, Landmark, MapFile, Surface},
};
use std::fs;

/// Write little-endian fields into a synthetic export.
fn put(body: &mut [u8], at: usize, words: &[u32]) {
    for (field, value) in body[at..].as_chunks_mut::<4>().0.iter_mut().zip(words) {
        field.copy_from_slice(&value.to_le_bytes());
    }
}

/// A 9 by 4 terrain with one of each attribute. An actor sits between the
/// two marker records in file order. The linked list traverses them backwards.
fn body() -> Vec<u8> {
    let mut b = vec![0; 352];
    put(&mut b, 0, &[328]);
    put(&mut b, 8, &[1, 1, 24]);
    put(&mut b, 24, &[0x5343524c, 32, 32, 9, 4, 288, 128, 64]);
    for (index, slot) in b[64..100].iter_mut().enumerate() {
        *slot = index as u8;
    }
    put(&mut b, 128, &[172, 252]);
    put(&mut b, 148, &[16, 33 << 8, 80 << 8, 0, 0]);
    put(&mut b, 200, &[178, 0, 0, 0, 148]);
    put(&mut b, 252, &[8, 4 << 8, 7 << 8, 0, 200]);
    put(&mut b, 320, &[8, 128]);
    b[328..332].copy_from_slice(b"MAPD");
    put(&mut b, 332, &[320]);
    b[336..340].copy_from_slice(b"CPLC");
    put(&mut b, 340, &[324]);
    b
}

/// Wrap a raw body in an uncompressed chunk.
fn pack(body: &[u8]) -> Vec<u8> {
    let mut file = vec![0; 24];
    let len = body.len() as u32;
    file[8..12].copy_from_slice(&len.to_be_bytes());
    put(&mut file, 16, &[len, len]);
    file.extend_from_slice(body);
    file
}

#[test]
fn attribute_order_masks_and_subtile_positions_survive_round_trip() {
    let mut data = body();
    let map = convert(&pack(&data)).unwrap();
    assert_eq!(map.dimensions(), [9, 4]);
    assert_eq!(map.surface(Tile(6, 0)), Some(Surface::Road));
    assert_eq!(map.surface(Tile(2, 1)), Some(Surface::CliffSouth));
    assert_eq!(
        map.surface(Tile(7, 3)),
        Some(Surface::DownhillRoadSouthEast)
    );
    assert_eq!(map.surface(Tile(8, 3)), Some(Surface::Underground));
    let masks = [
        7, 0, 1, 0, 4, 4, 1, 1, 1, 6, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 4,
    ];
    for (i, mask) in masks.into_iter().enumerate() {
        let cell = map.surface(Tile((i % 9) as u8, (i / 9) as u8)).unwrap();
        assert_eq!(cell.movement_mask(), mask);
        assert_eq!(cell.buildable(), matches!(i, 0 | 6 | 19..=34));
    }
    assert_eq!(
        map.landmarks(),
        &[
            Landmark {
                kind: Kind::Start,
                at: [32, 56]
            },
            Landmark {
                kind: Kind::Oil,
                at: [264, 640]
            }
        ]
    );
    // Bytes in unused sections and entity metadata cannot affect the exported file.
    data[100..128].fill(0xff);
    data[232..252].fill(0xab);
    assert_eq!(convert(&pack(&data)).unwrap().document(), map.document());
    assert_eq!(
        MapFile::parse(&map.document()).unwrap(),
        MapFile::Layout(map)
    );
}

#[test]
fn compressed_chunks_can_copy_across_boundaries_and_overlap() {
    let mut file = pack(b"AB");
    file[8..12].copy_from_slice(&9u32.to_be_bytes());
    file.extend_from_slice(&[7, 0, 0, 0, 5, 0, 0, 0, 1, 0, 5, 2, b'!']);
    assert_eq!(unpack(&file).unwrap(), b"ABABABAB!");
    for cut in 0..file.len() {
        assert!(unpack(&file[..cut]).is_err());
    }
    for distance in [0, 3] {
        let n = file.len();
        file[n - 2] = distance;
        assert!(unpack(&file).is_err());
    }
    file[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(unpack(&file).is_err());
}

#[test]
fn rejects_bad_exports_cycles_unknown_cells_and_out_of_bounds_markers() {
    for (at, value) in [
        (0, u32::MAX),
        (16, 0),
        (36, 256),
        (52, 120),
        (132, 129),
        (164, 252),
        (152, 288 << 8),
        (256, u32::MAX),
        (320, 0),
        (332, 340),
    ] {
        let mut b = body();
        put(&mut b, at, &[value]);
        assert!(convert(&pack(&b)).is_err(), "field {at}");
    }
    let mut b = body();
    b[75] = 99;
    assert!(
        convert(&pack(&b))
            .unwrap_err()
            .to_string()
            .contains("99 at (2,1)")
    );
}

#[test]
fn batch_reports_failures_preserves_existing_files_and_needs_no_source_for_reload() {
    let dir = std::env::temp_dir().join(format!(
        "cco-layout-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = dir.join("input");
    let dest = dir.join("output");
    fs::create_dir(&dir).unwrap();
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("Multi")).unwrap();
    let good = pack(&body());
    for name in ["one.LPS", "Multi/two.lpm"] {
        fs::write(source.join(name), &good).unwrap();
    }
    fs::write(source.join("broken.lps"), [0, 1]).unwrap();
    fs::write(source.join("other.mis"), [1, 2]).unwrap();
    assert!(run(&source, &dest).is_err());
    let report = fs::read(dest.join("report.json")).unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&report).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().filter(|v| v.get("error").is_some()).count(), 1);
    assert!(run(&source, &dest).is_err());
    assert_eq!(fs::read(dest.join("report.json")).unwrap(), report);
    fs::remove_dir_all(&source).unwrap();
    for file in ["singleplayer/one.json", "multiplayer/two.json"] {
        let json = fs::read(dest.join(file)).unwrap();
        assert_eq!(MapFile::parse(&json).unwrap().document(), json);
    }
    fs::remove_dir_all(dir).unwrap();
}
