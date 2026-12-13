//! Skirmish setup, command palette, pause and post-match report.
use crate::{Match, controls::Controls};
use bevy::prelude::*;
use cco_core::{Action, Outcome, Product, Replay};

/// Opponent selection is local. Only issued commands and production settings are recorded.
#[derive(Default)]
pub struct Opponent {
    pub custom: Option<cco_core::Map>,
    pub strategy: Option<cco_ai::Bot>,
    pub level: cco_core::Difficulty,
    pub brain: Option<cco_ai::Commander>,
}

impl Opponent {
    /// Preserve the original scripted match as a selectable baseline.
    fn cycle(&mut self) {
        let bots = cco_ai::BOTS;
        self.strategy = match self.strategy {
            None => Some(bots[0]),
            Some(bot) => bots
                .iter()
                .position(|&b| b == bot)
                .and_then(|i| bots.get(i + 1).copied())
                .or_else(|| self.custom.as_ref().map(|_| bots[0])),
        };
    }

    /// Initialize an external controller on the selected arena.
    fn start(&mut self) -> Replay {
        if let Some(bot) = self.strategy {
            let map = self.custom.clone().unwrap_or_else(cco_core::Map::basin);
            self.brain =
                Some(cco_ai::Commander::new(&map, 9, 1, bot.into()).expect("validated setup"));
            Replay::duel(map, 9, [cco_core::Difficulty::Normal, self.level])
                .expect("validated setup")
        } else {
            self.brain = None;
            Replay::parse(include_bytes!("../../../fixtures/basin.json"))
                .unwrap()
                .into_live()
        }
    }
}

/// Presentation state. Pauses never generate simulation ticks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Setup,
    Running,
    Paused,
    Results,
}

/// A row has one shared rectangle for rendering and hit testing.
#[derive(Component, Clone, Copy)]
pub struct Row(usize);

/// Start with an empty overlay on the navigation-only maps.
pub fn setup(mut commands: Commands, game: Res<Match>) {
    if game.replay.world().skirmish().is_none() {
        return;
    }
    for i in 0..15 {
        commands.spawn((
            Row(i),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                padding: UiRect::axes(px(12), px(0)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::NONE),
            Text::new(""),
            TextColor(Color::WHITE),
            TextFont::default(),
        ));
    }
}

/// Reserve the right command panel so clicks cannot pass through to the ground.
pub fn over_panel(cursor: Vec2, width: f32) -> bool {
    cursor.x >= width - 248. && cursor.y <= 508.
}

/// Button identities are independent of their localized presentation.
#[derive(Clone, Copy)]
enum Intent {
    Start,
    Bot,
    Level,
    Slow,
    Resume,
    Pause,
    Restart,
    Order(Action),
    Sound,
}

/// A single positioned label or command button.
struct Item {
    text: String,
    size: f32,
    height: f32,
    intent: Option<(KeyCode, Intent)>,
    disabled: bool,
    color: Color,
}

impl Item {
    /// Plain row used for headers, totals and order status.
    fn label(text: impl Into<String>, size: f32, height: f32, color: Color) -> Self {
        Self {
            text: text.into(),
            size,
            height,
            intent: None,
            disabled: false,
            color,
        }
    }
    /// Click and keyboard share the same command path.
    fn button(text: impl Into<String>, key: KeyCode, intent: Intent) -> Self {
        Self {
            intent: Some((key, intent)),
            ..Self::label(text, 14., 34., Color::WHITE)
        }
    }
}

/// Populate the panel solely from the current match and selection.
fn rows(game: &Match, controls: &Controls) -> Vec<Item> {
    let w = game.replay.world();
    let b = w.skirmish().unwrap();
    let [us, them] = &b.sides;
    let cyan = Color::srgb(0.28, 0.9, 0.98);
    let muted = Color::srgb(0.69, 0.78, 0.83);
    let gold = Color::srgb(1., 0.78, 0.35);
    let sound = Item::button(
        if game.muted {
            "[M]  Sound off"
        } else {
            "[M]  Sound on"
        },
        KeyCode::KeyM,
        Intent::Sound,
    );
    match game.phase {
        Phase::Setup => vec![
            Item::label("SERIES 9    /    MIRROR MATCH", 14., 38., cyan),
            Item::label("The Basin", 32., 58., Color::WHITE),
            Item::label(
                "Destroy the red headquarters. Defend yours.",
                15.,
                34.,
                gold,
            ),
            Item::label(
                "Build a converter, then a factory. Train robots\nand send them across the river. Both sides start\nwith 240 credits and one scout.",
                14.,
                78.,
                muted,
            ),
            Item::button(
                format!(
                    "[B]       Opponent    {}",
                    game.opponent
                        .strategy
                        .map_or("Script".into(), |b| format!("{b:?}"))
                ),
                KeyCode::KeyB,
                Intent::Bot,
            ),
            Item::button(
                format!(
                    "[L]       Difficulty  {}",
                    if game.opponent.strategy.is_some() {
                        format!("{:?}", game.opponent.level)
                    } else {
                        "Fixed (select a bot)".into()
                    }
                ),
                KeyCode::KeyL,
                Intent::Level,
            ),
            Item::button("[Enter]   Start skirmish", KeyCode::Enter, Intent::Start),
            Item::button("[H]       Start at half speed", KeyCode::KeyH, Intent::Slow),
            sound,
        ],
        Phase::Paused => vec![
            Item::label("PAUSED", 27., 66., cyan),
            Item::label(
                "Left drag selects. Right click orders movement.\nQ sends all units to the enemy headquarters.\nF9 saves a replay of completed ticks.",
                14.,
                80.,
                muted,
            ),
            Item::button("[Space]   Resume", KeyCode::Space, Intent::Resume),
            sound,
        ],
        Phase::Results => {
            let title = match b.result {
                Some(Outcome::Winner(0)) => "Victory",
                Some(Outcome::Winner(_)) => "Defeat",
                _ => "Draw",
            };
            vec![
                Item::label(
                    format!("BASIN    /    FINAL TICK {}", w.tick()),
                    14.,
                    42.,
                    cyan,
                ),
                Item::label(title, 32., 60., Color::WHITE),
                Item::label("               BLUE      RED", 14., 28., gold),
                Item::label(
                    format!(
                        "HQ integrity   {:>4}     {:>4}\nCredits        {:>4}     {:>4}\nOil delivered  {:>4}     {:>4}",
                        us.hq, them.hq, us.credits, them.credits, us.delivered, them.delivered
                    ),
                    15.,
                    80.,
                    muted,
                ),
                Item::label(
                    if game.feedback.starts_with("Replay ") {
                        game.feedback.as_str()
                    } else {
                        "F9 saves this match to target/last-match.json"
                    },
                    14.,
                    34.,
                    muted,
                ),
                Item::button("[Enter]   New skirmish", KeyCode::Enter, Intent::Restart),
            ]
        }
        Phase::Running => {
            let mut list = vec![
                Item::label(format!("BLUE   /   HQ  {} / 150", us.hq), 14., 30., cyan),
                Item::label(format!("{} credits", us.credits), 23., 38., gold),
                Item::label(
                    format!("Oil +{}    Cargo {}", us.delivered, us.cargo),
                    13.,
                    24.,
                    muted,
                ),
            ];
            if !game.playback {
                for (i, (key, name, item)) in [
                    (KeyCode::Digit1, "Converter", Product::Converter),
                    (KeyCode::Digit2, "Factory", Product::Factory),
                    (KeyCode::Digit3, "Scout", Product::Scout),
                    (KeyCode::Digit4, "Striker", Product::Striker),
                ]
                .into_iter()
                .enumerate()
                {
                    let state = if (item == Product::Converter && us.converter)
                        || (item == Product::Factory && us.factory)
                    {
                        "Built".to_owned()
                    } else {
                        item.cost().to_string()
                    };
                    let mut row = Item::button(
                        format!("[{}] {:<11} {:>5}", i + 1, name, state),
                        key,
                        Intent::Order(Action::Purchase(item)),
                    );
                    row.disabled = us.blocked(item).is_some();
                    list.push(row);
                }
                list.push(Item::button(
                    "[X] Cancel last",
                    KeyCode::KeyX,
                    Intent::Order(Action::Cancel),
                ));
                list.push(Item::button(
                    "[Q] Assault red HQ",
                    KeyCode::KeyQ,
                    Intent::Order(Action::Assault),
                ));
            }
            list.push(Item::label(
                us.queue.front().map_or_else(
                    || "Queue empty".into(),
                    |j| {
                        format!(
                            "{}x {:?}  {:.1}s",
                            us.queue.len(),
                            j.product,
                            j.remaining as f32 / 5.
                        )
                    },
                ),
                13.,
                28.,
                cyan,
            ));
            let hp: u32 = controls
                .selected
                .iter()
                .filter_map(|id| w.health(*id))
                .map(u32::from)
                .sum();
            list.push(Item::label(
                match controls.selected.as_slice() {
                    [id] => format!(
                        "{}  {} HP",
                        if b.striker(*id) { "Striker" } else { "Scout" },
                        hp
                    ),
                    ids => format!("{} selected   {} HP", ids.len(), hp),
                },
                13.,
                26.,
                muted,
            ));
            list.push(Item::label(
                if game.feedback.is_empty() {
                    "Select a blue unit".to_string()
                } else {
                    game.feedback.clone()
                },
                13.,
                38.,
                gold,
            ));
            list.push(Item::button("[Space] Pause", KeyCode::Space, Intent::Pause));
            list
        }
    }
}

/// Process the chosen row before world input. Freeze simulation and interpolation together.
pub fn panel(
    mut game: ResMut<Match>,
    mut controls: ResMut<Controls>,
    window: Single<&Window>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut clock: ResMut<Time<Virtual>>,
    mut widgets: Query<(
        &Row,
        &mut Node,
        &mut Text,
        &mut TextFont,
        &mut TextColor,
        &mut BackgroundColor,
    )>,
) {
    if game.replay.world().skirmish().is_none() {
        return;
    }
    let items = rows(&game, &controls);
    let modal = game.phase != Phase::Running;
    let width = if modal { 452. } else { 232. };
    let x = if modal {
        (window.width() - width) * 0.5
    } else {
        window.width() - width - 12.
    };
    let top = if modal {
        ((window.height() - items.iter().map(|r| r.height + 2.).sum::<f32>()) * 0.5).max(0.)
    } else {
        12.
    };
    let mut action = None;
    for (row, mut node, mut text, mut font, mut color, mut bg) in &mut widgets {
        let Some(item) = items.get(row.0) else {
            node.display = Display::None;
            continue;
        };
        let y = top + items[..row.0].iter().map(|r| r.height + 2.).sum::<f32>();
        node.display = Display::Flex;
        node.left = px(x);
        node.top = px(y);
        node.width = px(width);
        node.height = px(item.height + 1.);
        let text_height = item.text.lines().count() as f32 * item.size * 1.22;
        node.padding.top = px(((item.height - text_height) * 0.5).max(0.));
        let hover = window
            .cursor_position()
            .is_some_and(|p| Rect::new(x, y, x + width, y + item.height).contains(p));
        if text.0 != item.text {
            text.0.clone_from(&item.text);
        }
        font.font_size = FontSize::Px(item.size);
        color.0 = if item.disabled {
            Color::srgb(0.57, 0.65, 0.68)
        } else {
            item.color
        };
        bg.0 = Color::srgb(0.035, 0.078, 0.105);
        if let Some((key, intent)) = item.intent {
            bg.0 = if hover {
                Color::srgb(0.05, 0.42, 0.51)
            } else if item.disabled {
                Color::srgb(0.085, 0.125, 0.15)
            } else {
                Color::srgb(0.035, 0.25, 0.31)
            };
            if keys.just_pressed(key) || (hover && mouse.just_pressed(MouseButton::Left)) {
                action = Some(intent);
            }
        }
    }
    if action.is_some() {
        mouse.clear_just_pressed(MouseButton::Left);
    }
    match action {
        Some(Intent::Bot) => game.opponent.cycle(),
        Some(Intent::Level) => {
            if game.opponent.strategy.is_none() {
                game.opponent.cycle();
            }
            let levels = cco_ai::LEVELS;
            let index = levels
                .iter()
                .position(|&l| l == game.opponent.level)
                .unwrap();
            game.opponent.level = levels[(index + 1) % levels.len()];
        }
        Some(Intent::Start | Intent::Slow) => {
            game.replay = game.opponent.start();
            clock.set_relative_speed(if matches!(action, Some(Intent::Slow)) {
                0.5
            } else {
                1.
            });
            game.phase = Phase::Running;
            game.feedback = "Build a converter".into();
        }
        Some(Intent::Sound) => game.muted = !game.muted,
        Some(Intent::Pause) => {
            clock.pause();
            game.phase = Phase::Paused;
        }
        Some(Intent::Resume) => {
            clock.unpause();
            game.phase = Phase::Running;
        }
        Some(Intent::Restart) => {
            game.replay = game.opponent.start();
            game.playback = false;
            game.phase = Phase::Setup;
            game.previous.clear();
            game.feedback.clear();
            game.events.clear();
            *controls = Controls::new(true);
        }
        Some(Intent::Order(order)) => {
            let side = &game.replay.world().skirmish().unwrap().sides[0];
            let reason = match order {
                Action::Purchase(item) => side.blocked(item),
                Action::Cancel if side.queue.is_empty() => Some("Queue is empty"),
                _ => None,
            };
            if let Some(reason) = reason {
                game.feedback = reason.into();
            } else {
                game.replay.command(order);
                if order == Action::Assault {
                    game.feedback = "Assault ordered".into();
                }
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulate;

    /// Dispatch an actual command-row shortcut without advancing the simulation.
    fn press(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    #[test]
    fn menu_to_victory_and_new_match() {
        let mut app = App::new();
        app.insert_resource(Match {
            opponent: Default::default(),
            replay: Replay::parse(include_bytes!("../../../fixtures/basin.json"))
                .unwrap()
                .into_live(),
            playback: false,
            previous: vec![],
            phase: Phase::Setup,
            feedback: String::new(),
            events: vec![],
            muted: true,
        })
        .init_resource::<Time<Virtual>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Controls>()
        .add_systems(Startup, setup)
        .add_systems(Update, panel)
        .add_systems(FixedUpdate, simulate);
        app.world_mut().spawn(Window::default());
        app.update();
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(app.world().resource::<Match>().replay.world().tick(), 0);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Space);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(app.world().resource::<Match>().replay.world().tick(), 0);
        press(&mut app, KeyCode::Space);
        for tick in 0..210 {
            let key = match tick {
                0 => Some(KeyCode::Digit1),
                16 => Some(KeyCode::Digit2),
                37 | 55 | 94 | 135 | 163 | 190 => Some(KeyCode::Digit4),
                120 => Some(KeyCode::KeyQ),
                _ => None,
            };
            if let Some(key) = key {
                press(&mut app, key);
            }
            app.world_mut().run_schedule(FixedUpdate);
        }
        let game = app.world().resource::<Match>();
        assert!(game.phase == Phase::Results);
        assert_eq!(
            game.replay.world().skirmish().unwrap().result,
            Some(Outcome::Winner(0))
        );
        let mut replay = Replay::parse(&game.replay.completed_recording().unwrap()).unwrap();
        while replay.step().is_some() {}
        assert_eq!(replay.state_hash(), game.replay.state_hash());
        press(&mut app, KeyCode::Enter);
        let reset = app.world().resource::<Match>();
        assert!(reset.phase == Phase::Setup);
        assert_eq!(reset.replay.world().tick(), 0);

        // A selected bot must emit recorded orders without invoking the M4 script.
        press(&mut app, KeyCode::KeyB);
        press(&mut app, KeyCode::KeyL);
        press(&mut app, KeyCode::Enter);
        for _ in 0..50 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let live = app.world().resource::<Match>();
        assert_eq!(live.opponent.strategy, Some(cco_ai::Bot::Neon));
        let red = &live.replay.world().skirmish().unwrap().sides[1];
        assert_eq!(red.skill, Some(cco_core::Difficulty::High));
        assert!(red.factory);
        let mut recorded = Replay::parse(&live.replay.completed_recording().unwrap()).unwrap();
        while recorded.step().is_some() {}
        assert_eq!(live.replay.state_hash(), recorded.state_hash());
    }
}
