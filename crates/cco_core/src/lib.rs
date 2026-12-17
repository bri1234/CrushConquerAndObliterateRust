//! Deterministic simulation with no renderer, wall clock or platform input.
mod catalog;
pub use catalog::{Product, ProductionKind, Upgrade};
mod faction;
pub use faction::{Blueprint, Faction, MIRROR, Rules};
pub mod landscape;
mod map;
pub use map::{Base, Brush, Deployment, Map, SIDE, Spawn, Terrain};
pub use world::domain::{
    Building, BuildingId, BuildingKind, BuildingState, ProductionOrderId, UnitKind,
};
pub use world::formation::Formation;
pub use world::navigation::{Contact, Fog};
pub use world::placement::{PlacementError, Site};
pub use world::skirmish::transport::{Flight, GLIDER_CAPACITY};
mod replay;
mod world;
pub use world::skirmish::{
    Action, Difficulty, Job, Outcome, ProductionBlockReason, Side, Skirmish,
};

pub use replay::{Error, REPLAY_VERSION, RULESET_VERSION, Replay, SNAPSHOT_VERSION};
use serde::{Deserialize, Serialize};
pub use world::{Event, MAX_WAYPOINTS, World};

/// Shared time limit for victory, live battles and recorded battle input.
const BATTLE_TICKS: u32 = 1800;

/// One tile in signed 32.32 units.
const ONE: i64 = 1 << 32;
/// Width and height of each independent M0 test map.
const SIZE: u8 = 12;

/// A tile coordinate in the input stream, validated before execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tile(pub u8, pub u8);

impl Tile {
    /// Check both axes before converting to world coordinates.
    fn valid(self) -> bool {
        self.0 < SIZE && self.1 < SIZE
    }
}

/// Signed 32.32 world position in tiles. Only whole tiles are used in M2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Position(i64, i64);

impl From<Tile> for Position {
    fn from(tile: Tile) -> Self {
        Self(i64::from(tile.0) * ONE, i64::from(tile.1) * ONE)
    }
}

impl Position {
    /// Floor to the containing tile. Valid world positions are nonnegative.
    fn tile(self) -> Tile {
        Tile((self.0 >> 32) as u8, (self.1 >> 32) as u8)
    }

    /// Take one bounded cardinal step, resolving the X axis first.
    fn step(self, goal: Tile) -> Self {
        let target = Self::from(goal);
        if self.0 != target.0 {
            Self(self.0 + (target.0 - self.0).signum() * ONE, self.1)
        } else {
            Self(self.0, self.1 + (target.1 - self.1).signum() * ONE)
        }
    }
}

/// Isolated, synthetic rulesets for the five M0 baseline cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Movement,
    Construction,
    Collection,
    Combat,
    Visibility,
    Navigation,
    Skirmish,
    Duel,
}

/// A single scheduled order. Sequence numbers are unique per player and tick.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    tick: u32,
    player: u8,
    sequence: u32,
    order: Order,
}

/// Player intentions. Hits are synthetic test inputs for damage accounting.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Order {
    Move { unit: u32, to: Tile },
    March { unit: u32, to: Tile },
    Waypoint { unit: u32, to: Tile },
    Stop { unit: u32 },
    Build { at: Tile },
    Load,
    Deliver,
    Action(Action),
    Hit { target: u32 },
}
