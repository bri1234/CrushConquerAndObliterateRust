//! Top-down map editor. Playtests open a snapshot in a separate game window.
mod landscape;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use cco_core::landscape::{MapFile, Surface};
use cco_core::{Brush, Map, SIDE, Terrain, Tile};
use landscape::View;
use std::{
    fs,
    path::PathBuf,
    process::{Child, Command},
};

const BRUSHES: [(Brush, &str); 9] = [
    (Brush::Paint(Terrain::Sand), "Sand"),
    (Brush::Paint(Terrain::Rock), "Rock"),
    (Brush::Paint(Terrain::Water), "Water"),
    (Brush::Paint(Terrain::Oil), "Oil deposit"),
    (Brush::Spawn(0), "Blue scout"),
    (Brush::Spawn(1), "Red scout"),
    (Brush::Base(0, 3), "Blue HQ"),
    (Brush::Base(1, 3), "Red HQ"),
    (Brush::Erase, "Remove actor"),
];
const KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// The editor owns a validated document, its undo history and the last on-disk version.
#[derive(Resource)]
struct Document {
    map: MapFile,
    view: View,
    sample: Option<Surface>,
    path: PathBuf,
    saved: Option<Vec<u8>>,
    history: Vec<MapFile>,
    brush: usize,
    status: String,
    child: Option<Child>,
    preview: Option<PathBuf>,
}

impl Document {
    /// Refuse to replace an unreadable or unrelated document.
    fn open(path: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let saved = match fs::read(&path) {
            Ok(data) => Some(data),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };
        let map = match &saved {
            Some(bytes) => MapFile::parse(bytes)?,
            None => MapFile::Battle(Map::basin()),
        };
        Ok(Self {
            view: Self::fit(&map),
            sample: None,
            map,
            path,
            saved,
            history: vec![],
            brush: 0,
            status: "Ready".into(),
            child: None,
            preview: None,
        })
    }

    /// Reset the viewport after opening or replacing a document.
    fn fit(map: &MapFile) -> View {
        match map {
            MapFile::Battle(_) => View::fit([SIDE; 2]),
            MapFile::Layout(m) => View::fit(m.dimensions()),
        }
    }

    /// Keep a bounded undo stack for painted tiles and reloads.
    fn remember(&mut self, old: MapFile) {
        if self.history.len() >= 128 {
            self.history.remove(0);
        }
        self.history.push(old);
    }

    /// Reject conflicting external edits instead of silently overwriting them.
    fn save(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Write;
        let bytes = self.map.document();
        MapFile::parse(&bytes)?;
        if let Some(old) = &self.saved {
            if fs::read(&self.path)? != *old {
                return Err("file changed on disk".into());
            }
            fs::write(&self.path, &bytes)?;
        } else {
            fs::File::create_new(&self.path)?.write_all(&bytes)?;
        }
        self.saved = Some(bytes);
        Ok(())
    }

    /// Apply the selected brush only in the matching document mode.
    fn apply(&mut self, t: Tile, erase: bool) {
        let before = self.map.clone();
        let result = match &mut self.map {
            MapFile::Battle(map) => map
                .edit(
                    t,
                    if erase {
                        Brush::Paint(Terrain::Sand)
                    } else {
                        BRUSHES[self.brush].0
                    },
                )
                .map_err(|e| e.to_string()),
            MapFile::Layout(map) => map
                .paint(
                    t,
                    if erase {
                        Surface::Open
                    } else {
                        self.sample.unwrap_or(landscape::BRUSHES[self.brush])
                    },
                )
                .map_err(|e| e.to_string()),
        };
        match result {
            Ok(()) if self.map != before => {
                self.remember(before);
                self.status = "Edited".into();
            }
            Err(e) => self.status = e,
            _ => {}
        }
    }

    /// Translate a pointer in the square canvas, excluding any letterboxing.
    fn tile(&self, local: Vec2) -> Option<Tile> {
        let dim = match &self.map {
            MapFile::Battle(_) => [SIDE; 2],
            MapFile::Layout(m) => m.dimensions(),
        };
        self.view.tile(local, dim)
    }

    /// Give the client a private snapshot. Leave the user's file untouched.
    fn play(&mut self, duel: bool) -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Write;
        let MapFile::Battle(map) = &self.map else {
            return Err("Terrain layout only. No playable scenario.".into());
        };
        if self.child.is_some() {
            return Err("close the open playtest first".into());
        }
        if duel {
            for p in 0..=1 {
                cco_ai::Analysis::scan(map, p)?;
            }
        }
        let path = std::env::temp_dir().join(format!(
            "cco-play-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mut file = fs::File::create_new(&path)?;
        self.preview = Some(path.clone());
        file.write_all(&self.map.document())?;
        drop(file);
        self.child = Some(
            Command::new(std::env::current_exe()?)
                .arg(if duel { "--arena" } else { "--map" })
                .arg(&path)
                .spawn()?,
        );
        Ok(())
    }

    /// Reap completed child processes and remove only the private snapshot.
    fn poll(&mut self) {
        if let Some(child) = &mut self.child
            && let Ok(Some(status)) = child.try_wait()
        {
            self.status = if status.success() {
                "Playtest closed".into()
            } else {
                "Playtest failed".into()
            };
            self.child = None;
        }
        if self.child.is_none()
            && let Some(path) = self.preview.take()
        {
            let _ = fs::remove_file(path);
        }
    }
}

/// Run the authoring surface without starting a simulation.
pub fn run(path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let doc = Document::open(path)?;
    if std::env::var_os("CCO_SMOKE").is_some() {
        fs::create_dir_all("target")?;
    }
    App::new()
        .insert_resource(doc)
        .insert_resource(ClearColor(Color::srgb_u8(9, 18, 26)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "CCO   /   Map editor".into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, setup)
        .add_systems(Update, (edit, draw, smoke).chain())
        .run();
    Ok(())
}

/// Canvas texture shared by both file versions.
#[derive(Resource)]
struct Canvas(Handle<Image>);

/// Palette and information rows.
#[derive(Component)]
struct Label(usize);

/// Initialize top-down canvas and labels once.
fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn(Camera2d);
    let handle = images.add(crate::field::image(480));
    commands.spawn((
        ImageNode::new(handle.clone()),
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
    ));
    commands.insert_resource(Canvas(handle));
    for i in 0..14 {
        commands.spawn((
            Label(i),
            BorderColor::all(Color::NONE),
            Text::new(""),
            TextColor(Color::WHITE),
            TextFont::default(),
            BackgroundColor(Color::NONE),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
        ));
    }
}

/// Shared layout for pointer conversion and drawing.
struct Layout {
    left: f32,
    top: f32,
    size: f32,
    scale: f32,
}
impl Layout {
    /// Fit grid and palette without stretching cells.
    fn new(window: &Window) -> Self {
        let scale = (window.height() / 720.)
            .min(window.width() / 1030.)
            .min(1.45);
        Self {
            scale,
            size: 624. * scale,
            left: (window.width() - 980. * scale) * 0.5,
            top: (window.height() - 624. * scale) * 0.5,
        }
    }
    /// Convert a logical pointer position to a validated grid coordinate.
    fn local(&self, p: Vec2) -> Option<Vec2> {
        let local = (p - Vec2::new(self.left, self.top)) / self.size;
        if local.min_element() < 0. || local.max_element() >= 1. {
            return None;
        }
        Some(local)
    }
    /// Return the exact hit rectangle for a brush.
    fn palette(&self, i: usize) -> Rect {
        let start = Vec2::new(
            self.left + self.size + 28. * self.scale,
            self.top + (91. + i as f32 * 36.) * self.scale,
        );
        Rect::from_corners(start, start + Vec2::new(328., 32.) * self.scale)
    }
}

/// Process keyboard shortcuts, palette clicks and continuous painting.
fn edit(
    mut doc: ResMut<Document>,
    window: Single<&Window>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut last: Local<Option<Tile>>,
) {
    doc.poll();
    let layout = Layout::new(&window);
    let cursor = window.cursor_position();
    for (i, key) in KEYS.iter().enumerate() {
        if keys.just_pressed(*key)
            || mouse.just_pressed(MouseButton::Left)
                && cursor.is_some_and(|p| layout.palette(i).contains(p))
        {
            doc.brush = i;
            doc.sample = None;
        }
    }
    if keys.just_pressed(KeyCode::KeyZ)
        && let Some(old) = doc.history.pop()
    {
        if Document::fit(&doc.map) != Document::fit(&old) {
            doc.view = Document::fit(&old);
        }
        doc.map = old;
        doc.status = "Undone".into();
    }
    if keys.just_pressed(KeyCode::F2) {
        doc.status = doc
            .save()
            .map_or_else(|e| e.to_string(), |_| "Saved".into());
    }
    if keys.just_pressed(KeyCode::F3) {
        match fs::read(&doc.path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                MapFile::parse(&bytes)
                    .map(|map| (map, bytes))
                    .map_err(|e| e.to_string())
            }) {
            Ok((map, bytes)) => {
                let old = std::mem::replace(&mut doc.map, map);
                doc.view = Document::fit(&doc.map);
                doc.remember(old);
                doc.saved = Some(bytes);
                doc.status = "Reloaded".into();
            }
            Err(err) => doc.status = err,
        }
    }
    if keys.just_pressed(KeyCode::F5) || keys.just_pressed(KeyCode::F6) {
        doc.status = doc
            .play(keys.just_pressed(KeyCode::F6))
            .map_or_else(|e| e.to_string(), |_| "Playtest opened".into());
    }
    let local = cursor.and_then(|p| layout.local(p));
    if let MapFile::Layout(m) = &doc.map {
        let dim = m.dimensions();
        doc.view.navigate(&keys, dim, local);
    }
    let tile = local.and_then(|p| doc.tile(p));
    if mouse.just_pressed(MouseButton::Middle)
        && let Some(t) = tile
        && let MapFile::Layout(m) = &doc.map
    {
        let surface = m.surface(t).expect("in bounds");
        doc.sample = Some(surface);
        doc.status = format!("Sampled {surface:?}");
    }
    if mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        if let Some(t) = tile
            && *last != tile
        {
            doc.apply(t, mouse.pressed(MouseButton::Right));
        }
        *last = tile;
    } else {
        *last = None;
    }
}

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
fn draw(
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

/// Exercise the normal save/reload path in a fresh smoke-test document.
fn smoke(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
    mut doc: ResMut<Document>,
) {
    if std::env::var_os("CCO_SMOKE").is_none() {
        return;
    }
    *frame += 1;
    if *frame == 3 && doc.saved.is_none() {
        doc.brush = 2;
        doc.apply(Tile(7, 3), false);
        doc.save().expect("new smoke map");
        let reloaded = Document::open(doc.path.clone()).unwrap();
        assert_eq!(doc.map, reloaded.map);
        doc.status = "Save and reload verified".into();
    }
    if *frame == 3 && matches!(doc.map, MapFile::Layout(_)) {
        // Check the editor's writer on a private copy and never save the source.
        let path = PathBuf::from(format!("target/editor-copy-{}.json", std::process::id()));
        let mut copy = Document::open(path.clone()).unwrap();
        assert!(copy.saved.is_none());
        copy.map = doc.map.clone();
        copy.save().unwrap();
        let reloaded = Document::open(path.clone()).unwrap();
        assert_eq!(doc.map, reloaded.map);
        fs::remove_file(path).unwrap();
        doc.status = "Layout save and reload verified".into();
    }
    if *frame == 60 {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk("target/editor.png"));
    }
    if *frame == 150 {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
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
        let mut loaded = Document::open(path.clone()).unwrap();
        assert_eq!(doc.map, loaded.map);
        assert!(loaded.play(false).is_err());
        assert!(loaded.play(true).is_err());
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
}
