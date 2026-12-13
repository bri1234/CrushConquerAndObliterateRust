//! Rendering of the editor canvas, hover overlay and tool palette.
use super::{
    BRUSHES, Canvas, Document, Label, Layout, Map, MapFile, SIDE, Terrain, Tile, View, landscape,
};
use bevy::prelude::*;
/// Render a readable grid independently of fog or player visibility.
fn raster(map: &Map, hover: Option<Tile>, image: &mut Image) {
    if image.width() != 480 {
        *image = crate::field::image(480);
    }
    let pixels = image.data.as_mut().unwrap().as_chunks_mut::<4>().0;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let t = Tile(x, y);
            let base = map
                .bases()
                .iter()
                .find(|b| x >= b.at.0 && y >= b.at.1 && x < b.at.0 + b.size && y < b.at.1 + b.size);
            let spawn = map.spawns().iter().find(|s| s.at == t);
            let color = match map.terrain(t).unwrap() {
                Terrain::Sand => [180, 148, 105],
                Terrain::Rock => [87, 79, 74],
                Terrain::Water => [28, 101, 132],
                Terrain::Oil => [243, 178, 53],
            };
            for j in 0..20usize {
                for i in 0..20usize {
                    let mut rgb = color;
                    let r = (i as i16 - 10).pow(2) + (j as i16 - 10).pow(2);
                    if let Some(b) = base {
                        rgb = if b.owner == 0 {
                            [19, 151, 192]
                        } else {
                            [204, 73, 55]
                        };
                    }
                    if let Some(s) = spawn
                        && r <= 58
                    {
                        rgb = if s.owner == 0 {
                            [12, 210, 255]
                        } else {
                            [255, 65, 41]
                        };
                    }
                    if map.terrain(t) == Some(Terrain::Oil) && r < 38 {
                        rgb = [37, 45, 43];
                    }
                    if i == 0 || j == 0 {
                        rgb = rgb.map(|c: u8| c.saturating_sub(28));
                    }
                    if hover == Some(t) && (i < 2 || j < 2 || i > 17 || j > 17) {
                        rgb = [255, 255, 255];
                    }
                    pixels[(y as usize * 20 + j) * 480 + x as usize * 20 + i][..3]
                        .copy_from_slice(&rgb);
                }
            }
        }
    }
}

/// Place a row inside the common sidebar. Map versions use distinct tools.
fn label(doc: &Document, i: usize, hover: Option<Tile>) -> (f32, f32, f32, String) {
    let file = || doc.path.file_name().unwrap_or_default().to_string_lossy();
    let position = || hover.map_or("-- --".into(), |Tile(x, y)| format!("{x} {y}"));
    let layout = match &doc.map {
        MapFile::Layout(m) => Some(m),
        MapFile::Battle(_) => None,
    };
    match i {
        0 => {
            let [w, h] = layout.map_or([SIDE; 2], |m| m.dimensions());
            (
                0.,
                30.,
                14.,
                format!("CCO    /    TERRAIN LAB      {w} x {h}"),
            )
        }
        1 => (
            30.,
            54.,
            25.,
            if layout.is_some() {
                "Terrain layout"
            } else {
                "Map editor"
            }
            .into(),
        ),
        2..=10 => {
            let n = i - 2;
            let name = if layout.is_some() {
                format!("{:?}", landscape::BRUSHES[n])
            } else {
                BRUSHES[n].1.into()
            };
            (
                91. + n as f32 * 36.,
                32.,
                15.,
                format!("  {}   {name}", n + 1),
            )
        }
        11 => {
            let text = if layout.is_some() {
                "F2  Save    F3  Reload    Z  Undo\nPage Up / Down  Zoom    Arrows  Pan\nHome  Fit    P  Ground access\nMiddle  Sample    Right  Clear"
            } else {
                "F2   Save        F3   Reload\nF5   Navigation  F6   Skirmish\nZ    Undo        RMB  Sand\nDrag to paint. Use 9 before moving HQ."
            };
            (420., 100., 14., text.into())
        }
        12 => match layout {
            Some(m) => (518., 49., 14., landscape::details(m, doc.view, hover)),
            None => (530., 32., 14., format!("{}   {}", position(), file())),
        },
        _ => {
            let status = if layout.is_some() {
                format!("{}   {}\n{}", position(), file(), doc.status)
            } else {
                doc.status.clone()
            };
            (568., 55., 14., status)
        }
    }
}

/// Update palette and document information in the same coordinate system as picking.
#[allow(clippy::type_complexity)]
pub(super) fn draw(
    doc: Res<Document>,
    window: Single<&Window>,
    canvas: Res<Canvas>,
    mut last: Local<Option<(MapFile, View, Option<Tile>)>>,
    mut images: ResMut<Assets<Image>>,
    mut board: Single<&mut Node, (With<ImageNode>, Without<Label>)>,
    mut labels: Query<(
        &Label,
        &mut Node,
        &mut Text,
        &mut TextColor,
        &mut TextFont,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    let l = Layout::new(&window);
    board.left = px(l.left);
    board.top = px(l.top);
    board.width = px(l.size);
    board.height = px(l.size);
    let hover = window
        .cursor_position()
        .and_then(|p| l.local(p))
        .and_then(|p| doc.tile(p));
    if last
        .as_ref()
        .is_none_or(|(map, view, t)| *view != doc.view || *t != hover || map != &doc.map)
    {
        let mut img = images.get_mut(&canvas.0).unwrap();
        match &doc.map {
            MapFile::Battle(map) => raster(map, hover, &mut img),
            MapFile::Layout(map) => landscape::raster(map, doc.view, hover, &mut img),
        }
        *last = Some((doc.map.clone(), doc.view, hover));
    }
    for (Label(i), mut node, mut text, mut color, mut font, mut bg, mut border) in &mut labels {
        let (y, h, size, title) = label(&doc, *i, hover);
        let selected = doc.sample.is_none() && *i == doc.brush + 2;
        if (2..=10).contains(i) && matches!(doc.map, MapFile::Layout(_)) {
            let [r, g, b] = landscape::color(landscape::BRUSHES[*i - 2], false);
            node.border.left = px(12. * l.scale);
            *border = BorderColor::all(Color::srgb_u8(r, g, b));
        } else {
            node.border.left = px(0.);
        }
        node.left = px(l.palette(0).min.x);
        node.top = px(l.top + y * l.scale);
        node.width = px(328. * l.scale);
        node.height = px(h * l.scale);
        node.padding.top = px(5. * l.scale);
        font.font_size = FontSize::Px(size * l.scale);
        if text.0 != title {
            text.0 = title;
        }
        color.0 = if *i == 0 || *i == 13 {
            Color::srgb_u8(88, 222, 230)
        } else {
            Color::WHITE
        };
        bg.0 = if selected {
            Color::srgb_u8(9, 112, 129)
        } else if (2..=10).contains(i) {
            Color::srgb_u8(22, 46, 61)
        } else {
            Color::NONE
        };
    }
}
