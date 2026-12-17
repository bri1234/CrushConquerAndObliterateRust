//! Skirmish setup, command palette, pause and post-match report.
use crate::{Match, arena::Arena, controls::Controls};
use bevy::prelude::*;
use cco_core::{Action, Faction, Product, Replay, Upgrade};
mod catalog;
mod feedback;
pub(crate) use feedback::placement_message;
use feedback::production_message;
mod rows;
mod save;
use rows::rows;
pub(crate) use save::Slot;

/// Opponent selection is local. Record the faction pairing, production settings and issued commands.
#[derive(Default)]
pub struct Opponent {
    pub factions: [Faction; 2],
    pub arena: Arena,
    catalog: Option<catalog::Catalog>,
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
                .or_else(|| (!matches!(self.arena, Arena::Basin)).then_some(bots[0])),
        };
    }

    /// Initialize an external controller on the selected arena.
    pub fn start(&mut self) -> Replay {
        let replay = if let Some(bot) = self.strategy {
            let (map, seed) = self.arena.resolve();
            self.brain = Some(
                cco_ai::Commander::for_factions(&map, seed, 1, bot.into(), self.factions)
                    .expect("validated setup"),
            );
            Replay::duel(map, seed, [cco_core::Difficulty::Normal, self.level])
                .expect("validated setup")
        } else {
            self.brain = None;
            Replay::parse(include_bytes!("../../../fixtures/basin.json"))
                .expect("bundled Basin recording is validated in CI")
                .into_live()
        };
        replay.with_factions(self.factions).expect("fresh match")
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

/// Keep rows available when leaving a navigation replay for skirmish setup.
pub fn setup(mut commands: Commands) {
    for i in 0..17 {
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
    cursor.x >= width - 248. && cursor.y <= 610.
}

/// Button identities are independent of their localized presentation.
#[derive(Clone, Copy)]
enum Intent {
    Maps,
    Page(bool),
    Select(usize),
    Random,
    Basin,
    CycleFaction(usize),
    Ready,
    Start,
    Bot,
    Level,
    Placement,
    Catalog,
    Slow,
    Resume,
    Pause,
    Save,
    Load,
    Watch,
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

/// Permanent keyboard bindings. Each page contains at most five rows.
type Shortcut = (KeyCode, &'static str, Product);
const PAGES: &[(&str, &[Shortcut])] = &[
    (
        "Basics",
        &[
            (KeyCode::Digit1, "1", Product::Converter),
            (KeyCode::Digit2, "2", Product::Factory),
            (KeyCode::Digit3, "3", Product::Scout),
            (KeyCode::Digit4, "4", Product::Striker),
        ],
    ),
    (
        "Advanced",
        &[
            (KeyCode::Digit5, "5", Product::Turbine),
            (KeyCode::Digit6, "6", Product::Depot),
            (KeyCode::Digit7, "7", Product::Reaper),
            (KeyCode::Digit8, "8", Product::SysTech),
            (KeyCode::Digit9, "9", Product::Glider),
        ],
    ),
    (
        "Industry",
        &[
            (KeyCode::KeyJ, "J", Product::Lab),
            (KeyCode::KeyK, "K", Product::MacroFactory),
            (KeyCode::KeyN, "N", Product::Seeder),
            (KeyCode::KeyV, "V", Product::Bulwark),
            (KeyCode::KeyY, "Y", Product::Radiator),
        ],
    ),
    (
        "Research",
        &[
            (KeyCode::KeyR, "R", Product::Research(Upgrade::Refining)),
            (KeyCode::KeyE, "E", Product::Research(Upgrade::Automation)),
            (KeyCode::KeyO, "O", Product::Research(Upgrade::Overhaul)),
        ],
    ),
    (
        "Defense",
        &[
            (KeyCode::KeyZ, "Z", Product::Wall),
            (KeyCode::KeyT, "T", Product::ArcTower),
            (KeyCode::KeyG, "G", Product::SolarTower),
        ],
    ),
];

/// Process the chosen row before world input. Freeze simulation and interpolation together.
#[allow(clippy::too_many_arguments)]
pub fn panel(
    slot: Res<Slot>,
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
    if game.playback && keys.just_pressed(KeyCode::Escape) {
        dispatch(Intent::Restart, &mut game, &mut controls, &mut clock, &slot);
        return;
    }
    let items = rows(&game, &controls);
    let modal = game.phase != Phase::Running && !(game.playback && game.phase == Phase::Paused);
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
    let mut action = (game.phase == Phase::Running
        && !game.playback
        && game.network.is_none()
        && keys.just_pressed(KeyCode::F5))
    .then_some(Intent::Save);
    if !modal
        && game.replay.world().skirmish().is_some()
        && !game.playback
        && let Some(&(_, _, item)) = PAGES
            .iter()
            .flat_map(|(_, page)| page.iter())
            .find(|(key, _, _)| keys.just_pressed(*key))
    {
        action = Some(Intent::Order(Action::Purchase(item)));
    }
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
    if let Some(intent) = action {
        dispatch(intent, &mut game, &mut controls, &mut clock, &slot);
    }
}

/// Dispatch the same intent for keyboard and mouse after resolving hit tests.
fn dispatch(
    action: Intent,
    game: &mut Match,
    controls: &mut Controls,
    clock: &mut Time<Virtual>,
    slot: &Slot,
) {
    match action {
        Intent::Save | Intent::Load => slot.apply(action, game, controls, clock),
        Intent::Watch => {
            match crate::review::open(
                game,
                controls,
                std::path::Path::new("target/last-match.json"),
            ) {
                Ok(()) => {
                    clock.set_relative_speed(1.);
                    clock.unpause();
                }
                Err(err) => {
                    warn!("Replay open failed: {err}");
                    game.feedback = "Load failed. Save a replay with F9 first.".into();
                }
            }
        }
        Intent::Maps => {
            game.opponent.catalog = if game.opponent.catalog.is_some() {
                None
            } else {
                Some(catalog::Catalog::open(std::path::Path::new("local-maps")))
            };
        }
        Intent::Page(next) => {
            if let Some(list) = &mut game.opponent.catalog {
                list.turn(next);
            }
        }
        Intent::Select(index) => {
            let Some(list) = &mut game.opponent.catalog else {
                return;
            };
            let Some(arena) = list.choose(index) else {
                return;
            };
            game.opponent.catalog = None;
            game.opponent.arena = arena;
            game.opponent.strategy.get_or_insert(cco_ai::Bot::Neon);
            game.replay = game.opponent.start();
            *controls = Controls::new(game.replay.world(), 0);
        }
        Intent::Ready => {
            if let Some(link) = &mut game.network {
                link.session.ready();
            }
        }
        Intent::Random | Intent::Basin => {
            if matches!(action, Intent::Random) {
                game.opponent.arena = game.opponent.arena.roll();
                game.opponent.strategy.get_or_insert(cco_ai::Bot::Neon);
            } else {
                game.opponent.arena = Arena::Basin;
                game.opponent.strategy = None;
            }
            game.replay = game.opponent.start();
            *controls = Controls::new(game.replay.world(), 0);
        }
        Intent::CycleFaction(seat) => {
            let current = game.opponent.factions[seat];
            let index = Faction::ALL
                .iter()
                .position(|f| *f == current)
                .expect("current faction is in the roster");
            game.opponent.factions[seat] = Faction::ALL[(index + 1) % Faction::ALL.len()];
            game.replay = game.opponent.start();
        }
        Intent::Bot => game.opponent.cycle(),
        Intent::Level => {
            if game.opponent.strategy.is_none() {
                game.opponent.cycle();
            }
            let levels = cco_ai::LEVELS;
            let index = levels
                .iter()
                .position(|&l| l == game.opponent.level)
                .expect("selected difficulty is available");
            game.opponent.level = levels[(index + 1) % levels.len()];
        }
        Intent::Start | Intent::Slow => {
            game.replay = game.opponent.start();
            clock.set_relative_speed(if matches!(action, Intent::Slow) {
                0.5
            } else {
                1.
            });
            game.phase = Phase::Running;
            let faction = game.opponent.factions[0];
            game.feedback = format!("Build {}", faction.product(faction.rules().opening[0]).name);
        }
        Intent::Sound => game.muted = !game.muted,
        Intent::Pause => {
            clock.pause();
            game.phase = Phase::Paused;
        }
        Intent::Resume => {
            clock.unpause();
            game.phase = Phase::Running;
        }
        Intent::Restart => {
            clock.unpause();
            clock.set_relative_speed(1.);
            game.replay = game.opponent.start();
            game.playback = false;
            game.revision += 1;
            game.phase = Phase::Setup;
            game.previous.clear();
            game.feedback.clear();
            game.events.clear();
            *controls = Controls::new(game.replay.world(), 0);
        }
        Intent::Catalog => {
            controls.page = (controls.page + 1) % PAGES.len();
            controls.placing = None;
            game.feedback = PAGES[controls.page].0.into();
        }
        Intent::Placement => {
            controls.manual = !controls.manual;
            controls.placing = None;
            game.feedback = if controls.manual {
                "Choose a site with 1 or 2"
            } else {
                "Automatic sites"
            }
            .into();
        }
        Intent::Order(order) => {
            controls.placing = None;
            let Some(battle) = game.replay.world().skirmish() else {
                return;
            };
            let side = &battle.sides[game.player() as usize];
            let reason = match order {
                Action::Purchase(item) => side.blocked(item).map(production_message),
                Action::Cancel if side.queue.is_empty() => Some("Queue is empty"),
                _ => None,
            };
            if let Some(reason) = reason {
                game.feedback = reason.into();
            } else if let Action::Purchase(item) = order
                && (controls.manual || item.needs_site())
                && side.faction.product(item).size > 0
            {
                controls.placing = Some(item);
                game.feedback = "Click site / Esc cancels".into();
            } else {
                if let Some(link) = &mut game.network {
                    if !link.session.queue(&[cco_network::Intent::Action(order)]) {
                        game.feedback = "Order batch full".into();
                        return;
                    }
                } else {
                    game.replay.command(order);
                }
                if order == Action::Assault {
                    game.feedback = "Assault ordered".into();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
