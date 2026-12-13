//! Pixel checks run without a graphics adapter or installed terrain pack.
use super::*;
use cco_core::{Map, Replay};
use image::Rgba;
use std::fs;

fn game(marker: &str) -> Replay {
    let mut rows = vec![".".repeat(24); 24];
    rows[1].replace_range(8..9, marker);
    let doc = serde_json::json!({"version":3,"rows":rows,"bases":[],"spawns":[
        {"owner":0,"at":[1,1]}, {"owner":1,"at":[20,20]}]});
    Replay::battlefield(Map::parse(&serde_json::to_vec(&doc).unwrap()).unwrap(), 3).unwrap()
}

fn sample(img: &Image, x: usize, y: usize) -> [u8; 4] {
    let start = (y * img.width() as usize + x) * 4;
    img.data.as_ref().unwrap()[start..start + 4]
        .try_into()
        .unwrap()
}

fn render(painter: &mut Painter, game: &Replay) -> Image {
    let mut img = crate::field::image(1);
    painter.paint(game.world(), &mut img, 0, &[]);
    img
}

#[test]
fn discovery_updates_both_edges_without_disclosing_hidden_water() {
    let mut painter = Painter {
        art: Art::default(),
    };
    let mut wet = game("~");
    let mut dry = game(".");
    let mut cached = render(&mut painter, &wet);
    assert_eq!(sample(&cached, 340, 60), [9, 15, 23, 255]);
    assert!(cached.data == render(&mut painter, &dry).data);
    let fog: Vec<_> = (0..24)
        .flat_map(|y| (0..24).map(move |x| Tile(x, y)))
        .map(|t| wet.world().fog(0, t))
        .collect();
    for g in [&mut wet, &mut dry] {
        g.march(0, &[(1, Tile(2, 1))]);
        g.step().unwrap();
        g.step().unwrap();
    }
    painter.paint(wet.world(), &mut cached, 0, &fog);
    assert!(cached.data == render(&mut painter, &wet).data);
    let plain = render(&mut painter, &dry);
    assert_ne!(sample(&cached, 319, 60), sample(&plain, 319, 60));
    assert_ne!(sample(&cached, 340, 60), sample(&plain, 340, 60));
    assert_eq!(sample(&cached, 300, 60), sample(&plain, 300, 60));
    assert!(cached.data == render(&mut painter, &game_at_water_surface()).data);
}

/// J is the detailed medium-water code and shares native water artwork.
fn game_at_water_surface() -> Replay {
    let mut r = game("J");
    r.march(0, &[(1, Tile(2, 1))]);
    r.step().unwrap();
    r.step().unwrap();
    r
}

#[test]
fn custom_png_changes_visible_and_explored_pixels_only() {
    let dir = std::env::temp_dir().join(format!(
        "cco-terrain-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let solid = |w, h| RgbaImage::from_pixel(w, h, Rgba([231, 69, 123, 255]));
    solid(8, 8).save(dir.join("sand.png")).unwrap();
    solid(12, 9).save(dir.join("cliff.png")).unwrap();
    solid(1025, 1025).save(dir.join("road.png")).unwrap();
    fs::write(dir.join("rock.png"), b"broken").unwrap();
    let mut painter = Painter {
        art: Art::load(&dir),
    };
    for name in ["sand", "cliff", "road", "rock"] {
        fs::remove_file(dir.join(format!("{name}.png"))).unwrap();
    }
    fs::remove_dir(dir).unwrap();
    let mut g = game(".");
    let hash = g.state_hash();
    let visible = render(&mut painter, &g);
    assert_eq!(g.state_hash(), hash);
    assert_eq!(sample(&visible, 60, 60), [231, 69, 123, 255]);
    assert_eq!(sample(&visible, 820, 820), [9, 15, 23, 255]);
    for m in [
        Material::Cliff,
        Material::Road,
        Material::Rock,
        Material::Water,
    ] {
        assert!(painter.art.get(m).is_none());
    }
    g.march(0, &[(1, Tile(10, 1))]);
    for _ in 0..18 {
        g.step().unwrap();
    }
    let explored = render(&mut painter, &g);
    assert_eq!(sample(&explored, 60, 60), [77, 23, 41, 255]);
}

#[test]
fn transparency_keeps_the_generated_base_and_oil_ring() {
    let clear = RgbaImage::from_pixel(8, 8, Rgba([255, 0, 255, 0]));
    let brush = Brush {
        kind: Material::Oil,
        art: Some(&clear),
    };
    assert_eq!(brush.overlay(Vec3::ONE, 0, 0), Vec3::ONE);
    let patch = Patch {
        center: brush,
        sides: [brush; 4],
    };
    assert!(patch.sample(20, 8, 40)[0] > 200);
    assert!(patch.sample(20, 20, 40)[0] < 60);
}
