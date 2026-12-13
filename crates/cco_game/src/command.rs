//! Skirmish setup, command palette, pause and post-match report.
use crate::{Match, arena::Arena, controls::Controls};
use bevy::prelude::*;
use cco_core::{Action, Faction, Outcome, Product, Replay};

/// Opponent selection is local. Record the faction pairing, production settings and issued commands.
#[derive(Default)]
pub struct Opponent {
    pub factions: [Faction; 2],
    pub arena: Arena,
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
                .unwrap()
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

/// Start with an empty overlay on the navigation-only maps.
pub fn setup(mut commands: Commands, game: Res<Match>) {
    if game.replay.world().skirmish().is_none() {
        return;
    }
    for i in 0..16 {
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
    cursor.x >= width - 248. && cursor.y <= 590.
}

/// Button identities are independent of their localized presentation.
#[derive(Clone, Copy)]
enum Intent {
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

/// Page selection affects the visible buttons. Number keys always refer to
/// the same product, including when a different page is open.
const PRODUCTS: [(KeyCode, Product); 8] = [
    (KeyCode::Digit1, Product::Converter),
    (KeyCode::Digit2, Product::Factory),
    (KeyCode::Digit3, Product::Scout),
    (KeyCode::Digit4, Product::Striker),
    (KeyCode::Digit5, Product::Turbine),
    (KeyCode::Digit6, Product::Depot),
    (KeyCode::Digit7, Product::Reaper),
    (KeyCode::Digit8, Product::SysTech),
];

/// Populate the panel solely from the current match and selection.
fn rows(game: &Match, controls: &Controls) -> Vec<Item> {
    let w = game.replay.world();
    let b = w.skirmish().unwrap();
    let me = game.player();
    let us = &b.sides[me as usize];
    let [first, second] = us
        .faction
        .rules()
        .opening
        .map(|item| us.faction.product(item).name);
    let [blue_name, red_name] = b.sides.each_ref().map(|side| side.faction.rules().name);
    let team = if me == 0 { "BLUE" } else { "RED" };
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
    if let Some(link) = &game.network
        && game.phase == Phase::Setup
    {
        use cco_network::State;
        let session = &link.session;
        let mut lobby = vec![
            Item::label(
                format!("{blue_name} vs {red_name}    /    {team}"),
                14.,
                38.,
                cyan,
            ),
            Item::label(
                format!("{:?}    {}", session.report().role, session.address()),
                15.,
                40.,
                Color::WHITE,
            ),
        ];
        lobby.push(Item::label(
            game.opponent.arena.title(),
            18.,
            36.,
            Color::WHITE,
        ));
        if let Some(message) = &session.report().error {
            lobby.push(Item::label("Match stopped", 26., 48., gold));
            lobby.push(Item::label(message, 14., 64., Color::WHITE));
            lobby.push(Item::label(
                link.archive.as_deref().unwrap_or_default(),
                14.,
                34.,
                muted,
            ));
            lobby.push(Item::label("Close the window to exit.", 14., 34., muted));
            return lobby;
        }
        let status = match session.state() {
            State::Listening => "Waiting for guest",
            State::Negotiating => "Checking game and map",
            _ if session.peer_ready() => "Opponent ready",
            _ => "Waiting for opponent to confirm",
        };
        lobby.push(Item::label(status, 21., 50., gold));
        lobby.push(Item::label(format!("Build {first}, then {second}. Train units and\ndestroy the enemy headquarters.\nThe match begins when both players are ready."),14.,78.,muted));
        lobby.push(if session.local_ready() {
            Item::label("You are ready", 15., 34., cyan)
        } else {
            Item::button("[Enter]   Ready", KeyCode::Enter, Intent::Ready)
        });
        lobby.push(sound);
        return lobby;
    }
    match game.phase {
        Phase::Setup => vec![
            Item::label("SKIRMISH    /    FACTION SETUP", 14., 38., cyan),
            Item::label(game.opponent.arena.title(), 25., 46., Color::WHITE),
            Item::button(
                "[R]       Generate a new map",
                KeyCode::KeyR,
                Intent::Random,
            ),
            Item::button(
                "[T]       Return to The Basin",
                KeyCode::KeyT,
                Intent::Basin,
            ),
            Item::label(
                "Destroy the red headquarters. Defend yours.",
                15.,
                34.,
                gold,
            ),
            Item::label(
                format!(
                    "Build {first}, then {second}.\nYou start with {} credits and one {}.",
                    us.credits(),
                    us.faction.product(Product::Scout).name
                ),
                14.,
                52.,
                muted,
            ),
            Item::button(
                format!("[F]       Blue        {blue_name}"),
                KeyCode::KeyF,
                Intent::CycleFaction(0),
            ),
            Item::button(
                format!("[G]       Red         {red_name}"),
                KeyCode::KeyG,
                Intent::CycleFaction(1),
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
            let [blue, red] = &b.sides;
            let title = match b.result {
                Some(Outcome::Winner(p)) if p == me => "Victory",
                Some(Outcome::Winner(_)) => "Defeat",
                _ => "Draw",
            };
            vec![
                Item::label(
                    format!("{blue_name} vs {red_name}    /    TICK {}", w.tick()),
                    14.,
                    42.,
                    cyan,
                ),
                Item::label(title, 32., 60., Color::WHITE),
                Item::label("               BLUE      RED", 14., 28., gold),
                Item::label(
                    format!(
                        "HQ integrity   {:>4}     {:>4}\nCredits        {:>4}     {:>4}\nOil delivered  {:>4}     {:>4}",
                        blue.hq,
                        red.hq,
                        blue.credits(),
                        red.credits(),
                        blue.delivered,
                        red.delivered
                    ),
                    15.,
                    80.,
                    muted,
                ),
                Item::label(
                    if let Some(link) = &game.network {
                        link.archive.as_deref().unwrap_or_default()
                    } else if game.feedback.starts_with("Replay ") {
                        game.feedback.as_str()
                    } else {
                        "F9 saves this match to target/last-match.json"
                    },
                    14.,
                    34.,
                    muted,
                ),
                if game.network.is_some() {
                    Item::label("Match verified. Close the window to exit.", 14., 34., cyan)
                } else {
                    Item::button("[Enter]   New skirmish", KeyCode::Enter, Intent::Restart)
                },
            ]
        }
        Phase::Running => {
            let mut list = vec![
                Item::label(
                    format!("{team} / {} / HQ {}", us.faction.rules().name, us.hq),
                    12.,
                    30.,
                    cyan,
                ),
                Item::label(format!("{} credits", us.credits()), 23., 38., gold),
                Item::label(
                    format!("Oil +{}    Cargo {}", us.delivered, us.cargo),
                    13.,
                    24.,
                    muted,
                ),
            ];
            if !game.playback {
                let expanded = us.faction != Faction::Relay;
                if expanded {
                    list.push(Item::button(
                        if controls.advanced {
                            "[Tab] Show basics"
                        } else {
                            "[Tab] More units/sites"
                        },
                        KeyCode::Tab,
                        Intent::Catalog,
                    ));
                }
                let first = if expanded && controls.advanced { 4 } else { 0 };
                for (i, (key, item)) in PRODUCTS.into_iter().enumerate().skip(first).take(4) {
                    let name = us.faction.product(item).name;
                    let state = if us.built(item) {
                        "Built".to_owned()
                    } else {
                        us.price(item).to_string()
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
                    if controls.manual {
                        "[P] Sites: manual"
                    } else {
                        "[P] Sites: auto"
                    },
                    KeyCode::KeyP,
                    Intent::Placement,
                ));
                list.push(Item::button(
                    "[X] Cancel last",
                    KeyCode::KeyX,
                    Intent::Order(Action::Cancel),
                ));
                list.push(Item::button(
                    if me == 0 {
                        "[Q] Assault red HQ"
                    } else {
                        "[Q] Assault blue HQ"
                    },
                    KeyCode::KeyQ,
                    Intent::Order(Action::Assault),
                ));
            }
            list.push(Item::label(
                us.queue.front().map_or_else(
                    || "Queue empty".into(),
                    |j| {
                        format!(
                            "{}x {}  {:.1}s",
                            us.queue.len(),
                            us.faction.product(j.product).name,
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
                        w.unit_kind(*id)
                            .map_or("Removed", |kind| us.faction.product(kind.into()).name),
                        hp
                    ),
                    ids => format!("{} units  [F] {:?}", ids.len(), controls.formation),
                },
                13.,
                26.,
                muted,
            ));
            list.push(Item::label(
                if game.feedback.is_empty() {
                    "Select a friendly unit".to_string()
                } else {
                    game.feedback.clone()
                },
                13.,
                38.,
                gold,
            ));
            if game.network.is_none() {
                list.push(Item::button("[Space] Pause", KeyCode::Space, Intent::Pause));
            } else {
                list.push(sound);
            }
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
    if !modal
        && !game.playback
        && let Some(&(_, item)) = PRODUCTS.iter().find(|(key, _)| keys.just_pressed(*key))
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
    match action {
        Some(Intent::Ready) => {
            if let Some(link) = &mut game.network {
                link.session.ready();
            }
        }
        Some(Intent::Random | Intent::Basin) => {
            if matches!(action, Some(Intent::Random)) {
                game.opponent.arena = game.opponent.arena.roll();
                game.opponent.strategy.get_or_insert(cco_ai::Bot::Neon);
            } else {
                game.opponent.arena = Arena::Basin;
                game.opponent.strategy = None;
            }
            game.replay = game.opponent.start();
            *controls = Controls::new(game.replay.world(), 0);
        }
        Some(Intent::CycleFaction(seat)) => {
            let current = game.opponent.factions[seat];
            let index = Faction::ALL.iter().position(|f| *f == current).unwrap();
            game.opponent.factions[seat] = Faction::ALL[(index + 1) % Faction::ALL.len()];
            game.replay = game.opponent.start();
        }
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
            let faction = game.opponent.factions[0];
            game.feedback = format!("Build {}", faction.product(faction.rules().opening[0]).name);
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
            *controls = Controls::new(game.replay.world(), 0);
        }
        Some(Intent::Catalog) => {
            controls.advanced = !controls.advanced;
            controls.placing = None;
            game.feedback = if controls.advanced {
                "5 speeds up units. 6 repairs."
            } else {
                "Basic production"
            }
            .into();
        }
        Some(Intent::Placement) => {
            controls.manual = !controls.manual;
            controls.placing = None;
            game.feedback = if controls.manual {
                "Choose a site with 1 or 2"
            } else {
                "Automatic sites"
            }
            .into();
        }
        Some(Intent::Order(order)) => {
            controls.placing = None;
            let side = &game.replay.world().skirmish().unwrap().sides[game.player() as usize];
            let reason = match order {
                Action::Purchase(item) => side.blocked(item),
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
        None => {}
    }
}

#[cfg(test)]
mod tests;
