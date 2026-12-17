//! Build presentation rows without changing the simulation or handling input.
use super::{Controls, Intent, Item, Match, PAGES, Phase};
use bevy::prelude::*;
use cco_core::{Action, Faction, Outcome, Product, Side, Skirmish};

const CYAN: Color = Color::srgb(0.28, 0.9, 0.98);
const MUTED: Color = Color::srgb(0.69, 0.78, 0.83);
const GOLD: Color = Color::srgb(1., 0.78, 0.35);

/// Populate the panel solely from the current match and selection.
pub(super) fn rows(game: &Match, controls: &Controls) -> Vec<Item> {
    let w = game.replay.world();
    let Some(b) = w.skirmish() else {
        return Vec::new();
    };
    let me = game.player();
    let us = &b.sides[me as usize];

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
        Phase::Setup => match &game.opponent.catalog {
            Some(list) => list.rows(),
            None => setup(game, b, us, sound),
        },
        Phase::Paused if game.playback => running(game, controls, us, sound),
        Phase::Paused => vec![
            Item::label("PAUSED", 27., 66., CYAN),
            Item::label(
                "Left drag selects. Right click orders movement.\nShift+right click adds a stop. H halts the group.\nF9 saves a replay of completed ticks.",
                14.,
                80.,
                MUTED,
            ),
            Item::label(&game.feedback, 14., 34., GOLD),
            Item::button("[F5]      Save game", KeyCode::F5, Intent::Save),
            Item::button("[F8]      Load last save", KeyCode::F8, Intent::Load),
            Item::button("[Space]   Resume", KeyCode::Space, Intent::Resume),
            sound,
        ],
        Phase::Results => {
            let [blue, red] = &b.sides;
            let [blue_name, red_name] = b.sides.each_ref().map(|side| side.faction.rules().name);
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
                    CYAN,
                ),
                Item::label(title, 32., 60., Color::WHITE),
                Item::label("               BLUE      RED", 14., 28., GOLD),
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
                    MUTED,
                ),
                Item::label(
                    if let Some(link) = &game.network {
                        link.archive.as_deref().unwrap_or_default()
                    } else if game.playback {
                        "Seek on the timeline or press Space to replay"
                    } else if game.feedback.starts_with("Replay ") {
                        game.feedback.as_str()
                    } else {
                        "F9 saves this match to target/last-match.json"
                    },
                    14.,
                    34.,
                    MUTED,
                ),
                if game.network.is_some() {
                    Item::label("Match verified. Close the window to exit.", 14., 34., CYAN)
                } else {
                    Item::button("[Enter]   New skirmish", KeyCode::Enter, Intent::Restart)
                },
            ]
        }

        Phase::Running => running(game, controls, us, sound),
    }
}

/// Show the local roster picker or the network lobby before tick zero.
fn setup(game: &Match, b: &Skirmish, us: &Side, sound: Item) -> Vec<Item> {
    let me = game.player();
    let [first, second] = us
        .faction
        .rules()
        .opening
        .map(|item| us.faction.product(item).name);
    let [blue_name, red_name] = b.sides.each_ref().map(|side| side.faction.rules().name);
    let team = if me == 0 { "BLUE" } else { "RED" };

    if let Some(link) = &game.network {
        use cco_network::State;
        let session = &link.session;
        let mut lobby = vec![
            Item::label(
                format!("{blue_name} vs {red_name}    /    {team}"),
                14.,
                38.,
                CYAN,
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
            lobby.push(Item::label("Match stopped", 26., 48., GOLD));
            lobby.push(Item::label(message, 14., 64., Color::WHITE));
            lobby.push(Item::label(
                link.archive.as_deref().unwrap_or_default(),
                14.,
                34.,
                MUTED,
            ));
            lobby.push(Item::label("Close the window to exit.", 14., 34., MUTED));
            return lobby;
        }
        let status = match session.state() {
            State::Listening => "Waiting for guest",
            State::Negotiating => "Checking game and map",
            _ if session.peer_ready() => "Opponent ready",
            _ => "Waiting for opponent to confirm",
        };
        lobby.push(Item::label(status, 21., 50., GOLD));
        lobby.push(Item::label(format!("Build {first}, then {second}. Train units and\ndestroy the enemy headquarters.\nThe match begins when both players are ready."),14.,78.,MUTED));
        lobby.push(if session.local_ready() {
            Item::label("You are ready", 15., 34., CYAN)
        } else {
            Item::button("[Enter]   Ready", KeyCode::Enter, Intent::Ready)
        });
        lobby.push(sound);
        return lobby;
    }

    vec![
        Item::label("SKIRMISH    /    FACTION SETUP", 14., 38., CYAN),
        Item::label(game.opponent.arena.title(), 21., 46., Color::WHITE),
        Item::button("[C]       Choose a local map", KeyCode::KeyC, Intent::Maps),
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
            if game.feedback.starts_with("Load ") {
                &game.feedback
            } else {
                "Destroy the red headquarters. Defend yours."
            },
            15.,
            34.,
            GOLD,
        ),
        Item::label(
            format!(
                "Build {first}, then {second}.\nYou start with {} credits and one {}.",
                us.credits(),
                us.faction.product(Product::Scout).name
            ),
            14.,
            52.,
            MUTED,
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
        Item::button("[F8]      Load last save", KeyCode::F8, Intent::Load),
        Item::button("[F10]     Watch last replay", KeyCode::F10, Intent::Watch),
        Item::button("[Enter]   Start skirmish", KeyCode::Enter, Intent::Start),
        Item::button("[H]       Start at half speed", KeyCode::KeyH, Intent::Slow),
        sound,
    ]
}

/// Build the active command page and the current selection summary.
fn running(game: &Match, controls: &Controls, us: &Side, sound: Item) -> Vec<Item> {
    let me = game.player();
    let w = game.replay.world();
    let team = if me == 0 { "BLUE" } else { "RED" };

    let mut list = vec![
        Item::label(
            format!("{team} / {} / HQ {}", us.faction.rules().name, us.hq),
            12.,
            30.,
            CYAN,
        ),
        Item::label(format!("{} credits", us.credits()), 23., 38., GOLD),
        Item::label(
            format!("Oil +{}    Cargo {}", us.delivered, us.cargo),
            13.,
            24.,
            MUTED,
        ),
    ];
    if !game.playback {
        let expanded = us.faction != Faction::Relay;
        let page = if expanded { controls.page } else { 0 };
        if expanded {
            list.push(Item::button(
                format!("[Tab] Next: {}", PAGES[(page + 1) % PAGES.len()].0),
                KeyCode::Tab,
                Intent::Catalog,
            ));
        }
        for &(key, label, item) in PAGES[page].1 {
            let blocked = us.blocked(item);
            let name = us.faction.product(item).name;
            let state = if !item.defense() && us.built(item) {
                "Done".to_owned()
            } else {
                us.price(item).to_string()
            };
            let mut row = Item::button(
                format!("[{label}] {name:<13} {state:>3}"),
                key,
                Intent::Order(Action::Purchase(item)),
            );
            if item.defense() {
                let count = us
                    .buildings()
                    .filter(|b| b.product() == item && b.health().is_some())
                    .count();
                let detail = match item.tower_range() {
                    Some(r) => format!("Range {r} / {count} active"),
                    None => format!("{} HP / {count} active", us.faction.product(item).health),
                };
                row.text.push_str(&format!("\n{detail}"));
                row.height = 46.;
            }
            if let Product::Research(tech) = item {
                use cco_core::Upgrade::*;
                let bonus = match tech {
                    Refining => "Converter +10 oil",
                    Automation => "Factories -25% time",
                    Overhaul => "Depot 2x repair",
                };
                let detail = match blocked {
                    Some(cco_core::ProductionBlockReason::ResearchQueued) => "Research queued",
                    Some(cco_core::ProductionBlockReason::AlreadyResearched) | None => bonus,
                    Some(reason) => super::production_message(reason),
                };
                row.text.push_str(&format!("\n{detail}"));
                row.height = 46.;
            }
            row.disabled = blocked.is_some();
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
                if let Product::Research(_) = j.product {
                    let total = us.duration(j.product);
                    return format!(
                        "{}  {}%",
                        us.faction.product(j.product).name,
                        100 * (total - j.remaining) / total
                    );
                }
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
        CYAN,
    ));
    if let [id] = controls.selected.as_slice()
        && !game.playback
        && let Some(flight) = w.flight(me, *id)
    {
        let state = if flight.unloading() {
            "Pending"
        } else if flight.airborne() {
            "Flying"
        } else {
            "Landed"
        };
        let mut row = Item::button(
            format!(
                "[U] Unload {}/{} {state}",
                flight.used(),
                cco_core::GLIDER_CAPACITY
            ),
            KeyCode::KeyU,
            Intent::Order(Action::Unload { carrier: *id }),
        );
        row.disabled = flight.used() == 0;
        list.push(row);
    }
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
        MUTED,
    ));
    list.push(Item::label(
        if !controls.selected.is_empty() && game.feedback.is_empty() {
            if game.playback {
                "Inspecting selection"
            } else {
                "Shift+RMB route / H halt"
            }
            .to_string()
        } else if game.feedback.is_empty() {
            "Select a friendly unit".to_string()
        } else {
            game.feedback.clone()
        },
        13.,
        38.,
        GOLD,
    ));
    if game.network.is_none() && !game.playback {
        list.push(Item::button("[Space] Pause", KeyCode::Space, Intent::Pause));
    } else {
        list.push(sound);
    }
    list
}
