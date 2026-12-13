//! Top-down map editor. Playtests open a snapshot in a separate game window.
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use cco_core::{Brush, Map, SIDE, Terrain, Tile};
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
    map: Map,
    path: PathBuf,
    saved: Option<Vec<u8>>,
    history: Vec<Map>,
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
            Some(bytes) => Map::parse(bytes)?,
            None => Map::basin(),
        };
        Ok(Self {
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

    /// Reject conflicting external edits instead of silently overwriting them.
    fn save(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Write;
        let bytes = self.map.document();
        Map::parse(&bytes)?;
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

    /// Keep a bounded undo stack and never commit an invalid edit.
    fn apply(&mut self, t: Tile, brush: Brush) {
        let before = self.map.clone();
        match self.map.edit(t, brush) {
            Ok(()) if self.map != before => {
                if self.history.len() == 128 {
                    self.history.remove(0);
                }
                self.history.push(before);
                self.status = "Edited".into();
            }
            Err(e) => self.status = e.to_string(),
            _ => {}
        }
    }

    /// Give the client a private snapshot. Leave the user's file untouched.
    fn play(&mut self, duel: bool) -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Write;
        if self.child.is_some() {
            return Err("close the open playtest first".into());
        }
        if duel {
            for p in 0..=1 {
                cco_ai::Analysis::scan(&self.map, p)?;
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

/// Canvas texture, with 20 pixels per terrain cell.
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
    fn tile(&self, p: Vec2) -> Option<Tile> {
        let local = (p - Vec2::new(self.left, self.top)) / self.size;
        if local.min_element() < 0. || local.max_element() >= 1. {
            return None;
        }
        Some(Tile((local.x * 24.) as u8, (local.y * 24.) as u8))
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
        }
    }
    if keys.just_pressed(KeyCode::KeyZ)
        && let Some(old) = doc.history.pop()
    {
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
                Map::parse(&bytes)
                    .map(|map| (map, bytes))
                    .map_err(|e| e.to_string())
            }) {
            Ok((map, bytes)) => {
                let old = std::mem::replace(&mut doc.map, map);
                doc.history.push(old);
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
    if mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        let tile = cursor.and_then(|p| layout.tile(p));
        if let Some(t) = tile
            && *last != tile
        {
            let brush = if mouse.pressed(MouseButton::Right) {
                Brush::Paint(Terrain::Sand)
            } else {
                BRUSHES[doc.brush].0
            };
            doc.apply(t, brush);
        }
        *last = tile;
    } else {
        *last = None;
    }
}

/// Render a readable grid independently of fog or player visibility.
fn raster(map: &Map, hover: Option<Tile>, image: &mut Image) {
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

/// Update palette and document information in the same coordinate system as picking.
#[allow(clippy::type_complexity)]
fn draw(
    doc: Res<Document>,
    window: Single<&Window>,
    canvas: Res<Canvas>,
    mut last: Local<Option<(Map, Option<Tile>)>>,
    mut images: ResMut<Assets<Image>>,
    mut board: Single<&mut Node, (With<ImageNode>, Without<Label>)>,
    mut labels: Query<(
        &Label,
        &mut Node,
        &mut Text,
        &mut TextColor,
        &mut TextFont,
        &mut BackgroundColor,
    )>,
) {
    let l = Layout::new(&window);
    board.left = px(l.left);
    board.top = px(l.top);
    board.width = px(l.size);
    board.height = px(l.size);
    let hover = window.cursor_position().and_then(|p| l.tile(p));
    if last
        .as_ref()
        .is_none_or(|(map, t)| map != &doc.map || *t != hover)
    {
        raster(&doc.map, hover, &mut images.get_mut(&canvas.0).unwrap());
        *last = Some((doc.map.clone(), hover));
    }
    for (Label(i), mut node, mut text, mut color, mut font, mut bg) in &mut labels {
        let (y,h,size,title)=match *i{
            0=>(0.,30.,14.,"CCO    /    TERRAIN LAB      24 x 24".to_string()),
            1=>(30.,54.,28.,"Map editor".to_owned()),
            2..=10=>{let n=i-2; (91.+n as f32*36.,32.,15.,format!("  {}   {}",n+1,BRUSHES[n].1))},
            11=>(432.,94.,14.,"F2   Save        F3   Reload\nF5   Navigation  F6   Skirmish\nZ    Undo        RMB  Sand\nDrag to paint. Use 9 before moving HQ.".to_owned()),
            12=>(530.,32.,14.,format!("{}   {}",hover.map_or("-- --".into(),|Tile(x,y)|format!("{x:02} {y:02}")),doc.path.file_name().unwrap_or_default().to_string_lossy())),
            _=>(564.,60.,14.,doc.status.clone()),
        };
        let selected = *i == doc.brush + 2;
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
        doc.apply(Tile(7, 3), Brush::Paint(Terrain::Water));
        doc.save().expect("new smoke map");
        let reloaded = Document::open(doc.path.clone()).unwrap();
        assert_eq!(doc.map, reloaded.map);
        doc.status = "Save and reload verified".into();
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
        doc.apply(Tile(7, 3), Brush::Paint(Terrain::Water));
        doc.save().unwrap();
        let other = Document::open(path.clone()).unwrap();
        assert_eq!(doc.map, other.map);
        let mut game =
            cco_core::Replay::duel(other.map, 9, [cco_core::Difficulty::Normal; 2]).unwrap();
        game.step().unwrap();
        assert_eq!(game.world().map(), Some(&doc.map));
        fs::write(&path, b"changed outside the editor").unwrap();
        assert!(doc.save().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"changed outside the editor");
        fs::remove_file(path).unwrap();
    }
}
