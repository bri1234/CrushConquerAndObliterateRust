//! Versioned, ordered input and portable checkpoints.
mod checkpoint;
mod commands;
mod input;

use crate::{Command, Event, Faction, Scenario, World};
use serde::{Deserialize, Serialize};

/// Version four adds subcell steps to new games. Versions one through three retain tile movement.
pub const REPLAY_VERSION: u8 = 4;
/// Current network checkpoint schema.
pub const SNAPSHOT_VERSION: u8 = 4;
/// Increment for incompatible simulation changes, even when JSON is unchanged.
pub const RULESET_VERSION: u32 = 3;

/// Invalid external data is reported before advancing a match.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An input document cannot be decoded.
    #[error("invalid simulation document: {0}")]
    Json(#[from] serde_json::Error),
    /// Unsupported or ambiguous input schedule.
    #[error("invalid replay: {0}")]
    Schedule(&'static str),
    /// Checkpoint integrity or identity check failed.
    #[error("invalid checkpoint or mismatched replay")]
    Checkpoint,
}

/// Canonical input after sorting by tick, player and sequence.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ruleset: Option<u32>,
    seed: u64,
    scenario: Scenario,
    ticks: u32,
    commands: Vec<Command>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    map: Option<crate::Map>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    levels: Option<[crate::Difficulty; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    factions: Option<[Faction; 2]>,
}

/// A fixed-tick simulation driven only by the validated input stream.
pub struct Replay {
    input: Input,
    world: World,
}

impl Input {
    /// A replay can end before the scheduled horizon on a terminal battle tick.
    fn finished(&self, world: &World) -> bool {
        world.tick() == self.ticks || world.skirmish().is_some_and(|s| s.result.is_some())
    }

    /// The live world and checkpoint reconstruction use the same tick boundary.
    fn step(&self, world: &mut World) -> Option<Vec<Event>> {
        if self.finished(world) {
            return None;
        }
        Some(world.advance(self.commands_at(world.tick())))
    }
}

impl Replay {
    /// Scheduled tick count. A battle may reach a terminal outcome earlier.
    pub fn duration(&self) -> u32 {
        self.input.ticks
    }

    /// Restore the initial state of this validated recording without dropping orders.
    pub fn rewind(&mut self) {
        self.world = self
            .input
            .starting_world()
            .expect("validated scenario settings");
    }

    /// Exact format negotiated by this session, including legacy defaults.
    pub fn versions(&self) -> (u8, u8, Option<u32>) {
        (
            self.input.version,
            self.snapshot_version(),
            self.input.ruleset,
        )
    }

    /// Save only completed ticks so playback ends at the recorded boundary.
    pub fn completed_recording(&self) -> Option<Vec<u8>> {
        if self.world.tick() == 0 {
            return None;
        }
        let mut input = self.input.clone();
        input.ticks = self.world.tick();
        input.commands.retain(|c| c.tick < input.ticks);
        Some(serde_json::to_vec(&input).expect("recording is JSON representable"))
    }

    /// Export the sorted input for independent verification.
    pub fn recording(&self) -> Vec<u8> {
        serde_json::to_vec(&self.input).expect("recording is JSON representable")
    }

    /// True once the input ends or the battle reaches its outcome.
    pub fn finished(&self) -> bool {
        self.input.finished(&self.world)
    }

    /// Scenario seed used to initialize external controllers.
    pub fn seed(&self) -> u64 {
        self.input.seed
    }

    /// Access the state without exposing mutation to clients.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Execute exactly one tick, including empty batches. None means end of input.
    pub fn step(&mut self) -> Option<Vec<Event>> {
        self.input.step(&mut self.world)
    }
}
