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
    cursor.x >= width - 248. && cursor.y <= 550.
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
                    us.credits,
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
                        blue.hq, red.hq, blue.credits, red.credits, blue.delivered, red.delivered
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
                Item::label(format!("{} credits", us.credits), 23., 38., gold),
                Item::label(
                    format!("Oil +{}    Cargo {}", us.delivered, us.cargo),
                    13.,
                    24.,
                    muted,
                ),
            ];
            if !game.playback {
                for (i, (key, item)) in [
                    (KeyCode::Digit1, Product::Converter),
                    (KeyCode::Digit2, Product::Factory),
                    (KeyCode::Digit3, Product::Scout),
                    (KeyCode::Digit4, Product::Striker),
                ]
                .into_iter()
                .enumerate()
                {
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
                        us.faction.product(b.unit_product(*id)).name,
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
                && controls.manual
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

    /// Drive the same UI systems as the graphical executable without a renderer.
    fn client(replay: Replay, network: Option<crate::online::Online>) -> App {
        let mut app = App::new();
        app.insert_resource(Match {
            opponent: Default::default(),
            replay,
            network,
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
        .add_systems(Update, (crate::online::poll, panel).chain())
        .add_systems(FixedUpdate, simulate);
        app.world_mut().spawn(Window::default());
        app.update();
        app
    }

    #[test]
    fn lobby_shortcuts_and_guest_purchase_use_the_assigned_seat() {
        use cco_network::{Role, Session};
        use std::time::{Duration, Instant};
        let (host, blue) = Session::open(
            Role::Host,
            "127.0.0.1:0".parse().unwrap(),
            cco_core::Map::basin(),
            9,
        )
        .unwrap();
        let (guest, red) =
            Session::open(Role::Guest, host.address(), cco_core::Map::basin(), 9).unwrap();
        let link = |session| {
            Some(crate::online::Online {
                session,
                smoke: false,
                archive: None,
            })
        };
        let mut a = client(blue, link(host));
        let mut b = client(red, link(guest));
        press(&mut a, KeyCode::Enter);
        press(&mut b, KeyCode::KeyH);
        assert!(b.world().resource::<Match>().phase == Phase::Setup);
        press(&mut b, KeyCode::Enter);
        let start = Instant::now();
        let mut submitted = false;
        loop {
            for app in [&mut a, &mut b] {
                app.update();
                app.world_mut().run_schedule(FixedUpdate);
            }
            if !submitted && b.world().resource::<Match>().phase == Phase::Running {
                press(&mut b, KeyCode::Space);
                assert!(b.world().resource::<Match>().phase == Phase::Running);
                press(&mut b, KeyCode::Digit1);
                submitted = true;
            }
            if [&a, &b]
                .iter()
                .all(|app| app.world().resource::<Match>().replay.world().tick() >= 4)
            {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
        for app in [a, b] {
            let game = app.world().resource::<Match>();
            let [blue, red] = &game.replay.world().skirmish().unwrap().sides;
            assert_eq!(blue.credits, 240);
            assert_eq!(red.credits, 240 - Product::Converter.cost());
        }
    }

    #[test]
    fn faction_shortcuts_change_the_opening_and_survive_recording() {
        let mut app = client(
            Replay::parse(include_bytes!("../../../fixtures/basin.json"))
                .unwrap()
                .into_live(),
            None,
        );
        for faction in [Faction::Survivors, Faction::Mutants, Faction::Relay] {
            press(&mut app, KeyCode::KeyF);
            press(&mut app, KeyCode::KeyG);
            let game = app.world().resource::<Match>();
            assert_eq!(game.opponent.factions, [faction; 2]);
            assert_eq!(
                game.replay
                    .world()
                    .skirmish()
                    .unwrap()
                    .sides
                    .each_ref()
                    .map(|s| s.faction),
                [faction; 2]
            );
        }
        let game = app.world().resource::<Match>();
        assert_eq!(game.replay.world().health(1), Some(12));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Digit2);
        for _ in 0..18 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        press(&mut app, KeyCode::Digit1);
        for _ in 0..70 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let game = app.world().resource::<Match>();
        let battle = game.replay.world().skirmish().unwrap();
        assert!(
            battle
                .sides
                .iter()
                .all(|side| side.converter && side.factory)
        );
        assert_eq!(battle.sides[0].delivered, 64);
        let mut replay = Replay::parse(&game.replay.completed_recording().unwrap()).unwrap();
        while replay.step().is_some() {}
        assert_eq!(replay.state_hash(), game.replay.state_hash());
    }

    #[test]
    fn random_setup_keeps_the_preview_and_can_return_to_the_script() {
        let mut app = client(Opponent::default().start(), None);
        press(&mut app, KeyCode::KeyR);
        press(&mut app, KeyCode::KeyT);
        let game = app.world().resource::<Match>();
        assert_eq!(game.replay.world().map(), Some(&cco_core::Map::basin()));
        assert!(game.opponent.strategy.is_none());
        press(&mut app, KeyCode::KeyR);
        let game = app.world().resource::<Match>();
        let Arena::Random(seed) = game.opponent.arena else {
            panic!("expected a generated arena")
        };
        let map = cco_core::Map::arena(seed);
        assert_eq!(game.replay.world().map(), Some(&map));
        press(&mut app, KeyCode::KeyG);
        for _ in 0..4 {
            press(&mut app, KeyCode::KeyB);
        }
        press(&mut app, KeyCode::Enter);
        for _ in 0..55 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let game = app.world().resource::<Match>();
        assert_eq!(game.replay.world().map(), Some(&map));
        let red = &game.replay.world().skirmish().unwrap().sides[1];
        assert_eq!(red.faction, Faction::Survivors);
        assert!(red.factory && red.delivered > 0);
    }

    #[test]
    fn manual_shortcuts_wait_for_a_confirmed_position() {
        let mut app = client(Opponent::default().start(), None);
        for key in [KeyCode::Enter, KeyCode::KeyP, KeyCode::Digit1] {
            press(&mut app, key);
        }
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            app.world().resource::<Controls>().placing,
            Some(Product::Converter)
        );
        assert_eq!(
            app.world()
                .resource::<Match>()
                .replay
                .world()
                .skirmish()
                .unwrap()
                .sides[0]
                .credits,
            240
        );
        press(&mut app, KeyCode::KeyP);
        assert!(app.world().resource::<Controls>().placing.is_none());
    }

    #[test]
    fn menu_to_victory_and_new_match() {
        let mut app = client(
            Replay::parse(include_bytes!("../../../fixtures/basin.json"))
                .unwrap()
                .into_live(),
            None,
        );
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
