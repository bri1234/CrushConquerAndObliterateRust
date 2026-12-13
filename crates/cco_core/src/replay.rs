//! Versioned, ordered input and portable checkpoints.
use crate::{Command, Event, Scenario, World};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: u8,
    seed: u64,
    scenario: Scenario,
    ticks: u32,
    commands: Vec<Command>,
}

/// A complete tick boundary bound to a specific replay.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint<T> {
    version: u8,
    input: [u8; 32],
    checksum: [u8; 32],
    world: T,
}

/// A fixed-tick simulation driven only by the validated input stream.
pub struct Replay {
    input: Input,
    world: World,
}

/// Compact JSON in declared field order, using only integers, enums and arrays.
fn digest(value: &impl Serialize) -> [u8; 32] {
    Sha256::digest(serde_json::to_vec(value).expect("internal types are JSON representable")).into()
}

impl Replay {
    /// Parse a version-one recording. Reject duplicate keys regardless of arrival order.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut input: Input = serde_json::from_slice(bytes)?;
        if input.version != 1 {
            return Err(Error::Schedule("unsupported version"));
        }
        if !(1..=1_000_000).contains(&input.ticks) {
            return Err(Error::Schedule("invalid duration"));
        }
        if input
            .commands
            .iter()
            .any(|c| c.tick >= input.ticks || c.player > 1)
        {
            return Err(Error::Schedule("unknown player or out-of-range tick"));
        }
        let key = |c: &Command| (c.tick, c.player, c.sequence);
        input.commands.sort_unstable_by_key(key);
        if input.commands.windows(2).any(|p| key(&p[0]) == key(&p[1])) {
            return Err(Error::Schedule("duplicate command key"));
        }
        Ok(Self {
            world: World::initial(input.scenario, input.seed),
            input,
        })
    }

    /// Access the state without exposing mutation to clients.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Execute exactly one tick, including empty batches. None means end of input.
    pub fn step(&mut self) -> Option<Vec<Event>> {
        let tick = self.world.tick;
        if tick == self.input.ticks {
            return None;
        }
        let commands = &self.input.commands;
        let start = commands.partition_point(|c| c.tick < tick);
        let end = commands.partition_point(|c| c.tick <= tick);
        Some(self.world.advance(&commands[start..end]))
    }

    /// First eight SHA-256 bytes interpreted as a little-endian integer.
    pub fn state_hash(&self) -> u64 {
        let bytes = digest(&(self.input.version, &self.world));
        u64::from_le_bytes(bytes[..8].try_into().expect("SHA-256 contains 32 bytes"))
    }

    /// Serialize the current boundary including active movement destinations.
    pub fn snapshot(&self) -> Vec<u8> {
        let input = digest(&self.input);
        let checksum = digest(&(self.input.version, input, &self.world));
        serde_json::to_vec(&Checkpoint {
            version: self.input.version,
            input,
            checksum,
            world: &self.world,
        })
        .expect("checkpoint fields are JSON representable")
    }

    /// Replace the current state only after all checkpoint checks succeed.
    pub fn restore(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let saved: Checkpoint<World> = serde_json::from_slice(bytes)?;
        if saved.version != self.input.version
            || saved.input != digest(&self.input)
            || saved.checksum != digest(&(saved.version, saved.input, &saved.world))
            || saved.world.seed != self.input.seed
            || saved.world.scenario != self.input.scenario
            || saved.world.tick > self.input.ticks
            || !saved.world.valid()
        {
            return Err(Error::Checkpoint);
        }
        self.world = saved.world;
        Ok(())
    }
}
