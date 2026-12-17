//! Checkpoint integrity, deterministic state hashes and offline controller recovery.
use super::{Error, REPLAY_VERSION, Replay, SNAPSHOT_VERSION};
use crate::{BATTLE_TICKS, World};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A complete tick boundary bound to a specific replay.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint<T> {
    version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ruleset: Option<u32>,
    input: [u8; 32],
    checksum: [u8; 32],
    world: T,
}

/// Compact JSON in declared field order, using only integers, enums and arrays.
fn digest(value: &impl Serialize) -> [u8; 32] {
    Sha256::digest(serde_json::to_vec(value).expect("internal types are JSON representable")).into()
}

impl Replay {
    /// Reconstruct an unfinished offline battle and its external controller.
    /// Keep blue orders at the saved boundary. Red orders must be regenerated
    /// exactly by the supplied controller, including its hidden counters.
    pub fn resume_battle(
        mut self,
        tick: u32,
        mut decide: impl FnMut(&mut Self),
    ) -> Result<Self, Error> {
        if self.world.tick() != 0
            || self.input.version != REPLAY_VERSION
            || self.world.skirmish().is_none()
            || self.input.ticks != BATTLE_TICKS
            || tick >= self.input.ticks
            || self.input.commands.last().is_some_and(|c| c.tick > tick)
        {
            return Err(Error::Checkpoint);
        }
        let expected = digest(&self.input);
        self.input.commands.retain(|c| c.player == 0);
        for _ in 0..tick {
            decide(&mut self);
            self.step().ok_or(Error::Checkpoint)?;
        }
        if self.finished() || digest(&self.input) != expected {
            return Err(Error::Checkpoint);
        }
        Ok(self)
    }

    /// First eight SHA-256 bytes interpreted as a little-endian integer.
    pub fn state_hash(&self) -> u64 {
        let bytes = digest(&(self.input.version, &self.world));
        u64::from_le_bytes(bytes[..8].try_into().expect("SHA-256 contains 32 bytes"))
    }

    /// Keep Rust v1 checkpoints readable with their original checksum.
    pub(super) fn snapshot_version(&self) -> u8 {
        match self.input.version {
            REPLAY_VERSION => SNAPSHOT_VERSION,
            version => version,
        }
    }

    /// Serialize the current boundary including active movement destinations.
    pub fn snapshot(&self) -> Vec<u8> {
        let input = digest(&self.input);
        let version = self.snapshot_version();
        let checksum = digest(&(version, input, &self.world));
        serde_json::to_vec(&Checkpoint {
            version,
            ruleset: self.input.ruleset,
            input,
            checksum,
            world: &self.world,
        })
        .expect("checkpoint fields are JSON representable")
    }

    /// Replace the current state only after all checkpoint checks succeed.
    pub fn restore(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let saved: Checkpoint<serde_json::Value> = serde_json::from_slice(bytes)?;
        if saved.ruleset != self.input.ruleset
            || saved.version != self.snapshot_version()
            || saved.input != digest(&self.input)
        {
            return Err(Error::Checkpoint);
        }
        let world = self.restore_world(saved.world)?;
        if saved.checksum != digest(&(saved.version, saved.input, &world))
            || world.seed != self.input.seed
            || world.scenario != self.input.scenario
            || world.tick() > self.input.ticks
        {
            return Err(Error::Checkpoint);
        }
        self.world = world;
        Ok(())
    }

    /// Rebuild battle roles, bindings and IDs from the validated stream.
    /// Non-battle scenarios store directly decodable worlds with separate invariants.
    fn restore_world(&self, saved: serde_json::Value) -> Result<World, Error> {
        if self.world.skirmish().is_none() {
            let decoded: World = serde_json::from_value(saved)?;
            if !decoded.valid(&self.world) {
                return Err(Error::Checkpoint);
            }
            return Ok(decoded);
        }

        let tick = saved
            .get("tick")
            .and_then(|v| v.as_u64())
            .filter(|&t| t <= u64::from(self.input.ticks))
            .ok_or(Error::Checkpoint)?;
        let mut world = self.input.starting_world()?;
        while u64::from(world.tick()) < tick {
            self.input.step(&mut world).ok_or(Error::Checkpoint)?;
        }
        if serde_json::to_value(&world)? != saved {
            return Err(Error::Checkpoint);
        }
        Ok(world)
    }
}
