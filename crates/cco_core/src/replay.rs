//! Versioned, ordered input and portable checkpoints.
use crate::{Command, Event, Faction, MIRROR, Scenario, World};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
    /// Read v1 through v4 recordings. Reject duplicate keys regardless of arrival order.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut input: Input = serde_json::from_slice(bytes)?;
        if !matches!(
            (input.version, input.ruleset, input.factions, input.scenario),
            (1, None, None, _)
                | (2, Some(1), None, _)
                | (3, Some(2), Some(_), _)
                | (
                    REPLAY_VERSION,
                    Some(RULESET_VERSION),
                    Some(_),
                    Scenario::Duel | Scenario::Skirmish
                )
                | (
                    REPLAY_VERSION,
                    Some(RULESET_VERSION),
                    None,
                    Scenario::Navigation
                )
        ) {
            return Err(Error::Schedule("unsupported version"));
        }
        if input.version == 2
            && (input.scenario != Scenario::Duel
                || input.levels != Some([crate::Difficulty::Normal; 2]))
        {
            return Err(Error::Schedule("invalid multiplayer settings"));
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
        if input.scenario == Scenario::Skirmish
            && (input.ticks > 1800 || input.commands.iter().any(|c| c.player != 0))
        {
            return Err(Error::Schedule(
                "invalid skirmish duration or scripted player input",
            ));
        }
        let world = Self::starting_world(&input)?;
        Ok(Self { world, input })
    }

    /// Build tick zero without re-decoding or sorting the command stream.
    fn starting_world(input: &Input) -> Result<World, Error> {
        let mut world = World::initial(input.scenario, input.seed);
        if input.scenario == Scenario::Duel {
            if input.ticks > 1800 {
                return Err(Error::Schedule("duel exceeds tick limit"));
            }
            let map = input
                .map
                .as_ref()
                .ok_or(Error::Schedule("missing duel map"))?;
            world.populate_duel(map.clone())?;
            world.set_levels(input.levels.ok_or(Error::Schedule("missing difficulty"))?);
        } else if input.levels.is_some() {
            return Err(Error::Schedule("unexpected difficulty"));
        } else if input.scenario == Scenario::Navigation {
            let map = input
                .map
                .clone()
                .unwrap_or_else(|| crate::Map::generate(input.seed));
            map.validate()?;
            world.populate(map);
        } else if input.map.is_some() {
            return Err(Error::Schedule("unexpected map"));
        }
        if let Some(pair) = input.factions {
            if !matches!(input.scenario, Scenario::Duel | Scenario::Skirmish) {
                return Err(Error::Schedule("factions require a skirmish or duel"));
            }
            world.set_factions(pair);
        }
        world.set_subcells(input.version == REPLAY_VERSION);
        Ok(world)
    }

    /// Scheduled tick count. A battle may reach a terminal outcome earlier.
    pub fn duration(&self) -> u32 {
        self.input.ticks
    }

    /// Restore the initial state of this validated recording without dropping orders.
    pub fn rewind(&mut self) {
        self.world = Self::starting_world(&self.input).expect("validated scenario settings");
    }

    /// Start interactive play on a validated map and embed it in future recordings.
    pub fn battlefield(map: crate::Map, seed: u64) -> Result<Self, Error> {
        map.validate()?;
        let mut world = World::initial(Scenario::Navigation, seed);
        world.populate(map.clone());
        let input = Input {
            version: REPLAY_VERSION,
            ruleset: Some(RULESET_VERSION),
            factions: None,
            seed,
            scenario: Scenario::Navigation,
            ticks: 1_000_000,
            commands: vec![],
            map: Some(map),
            levels: None,
        };
        world.set_subcells(input.version == REPLAY_VERSION);
        Ok(Self { world, input })
    }

    /// Start a match with two external controllers. All decisions become replay input.
    pub fn duel(map: crate::Map, seed: u64, levels: [crate::Difficulty; 2]) -> Result<Self, Error> {
        let mut world = World::initial(Scenario::Duel, seed);
        world.populate_duel(map.clone())?;
        world.set_levels(levels);
        world.set_subcells(true);
        Ok(Self {
            world,
            input: Input {
                version: REPLAY_VERSION,
                ruleset: Some(RULESET_VERSION),
                factions: Some(MIRROR),
                seed,
                scenario: Scenario::Duel,
                ticks: 1800,
                commands: vec![],
                map: Some(map),
                levels: Some(levels),
            },
        })
    }

    /// Initialize two human seats with equal production rules and explicit format versions.
    pub fn multiplayer(map: crate::Map, seed: u64) -> Result<Self, Error> {
        Self::duel(map, seed, [crate::Difficulty::Normal; 2])
    }

    /// Bind a fresh scenario to its blue and red factions before any orders.
    pub fn with_factions(mut self, pair: [Faction; 2]) -> Result<Self, Error> {
        if self.world.tick() != 0
            || !self.input.commands.is_empty()
            || self.world.skirmish().is_none()
        {
            return Err(Error::Schedule("factions require a fresh battle"));
        }
        self.input.version = REPLAY_VERSION;
        self.input.ruleset = Some(RULESET_VERSION);
        self.input.factions = Some(pair);
        self.world.set_subcells(true);
        self.world.set_factions(pair);
        Ok(self)
    }

    /// Exact format negotiated by this session, including legacy defaults.
    pub fn versions(&self) -> (u8, u8, Option<u32>) {
        (
            self.input.version,
            self.snapshot_version(),
            self.input.ruleset,
        )
    }

    /// Submit an external command without enabling red orders in scripted matches.
    pub fn issue(&mut self, player: u8, action: crate::Action) {
        if self.input.scenario == Scenario::Duel && player <= 1 && !self.finished() {
            self.enqueue(player, [crate::Order::Action(action)]);
        }
    }

    /// Start a manual session from the recording's initial battlefield.
    pub fn into_live(mut self) -> Self {
        self.input.commands.clear();
        if self.world.map().is_some() {
            self.input.version = REPLAY_VERSION;
            self.input.ruleset = Some(RULESET_VERSION);
            if self.world.skirmish().is_some() {
                self.input.factions.get_or_insert(MIRROR);
            }
        }
        self.input.ticks = if self.world.skirmish().is_some() {
            1800
        } else {
            1_000_000
        };
        Self::parse(&self.recording()).expect("validated starting state")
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

    /// Queue one human economy or assault order for the next tick.
    pub fn command(&mut self, action: crate::Action) {
        if self.world.skirmish().is_none() || self.finished() {
            return;
        }
        self.enqueue(0, [crate::Order::Action(action)]);
    }

    /// Record resolved formation slots. The remote seat is legal only in duels.
    pub fn march(&mut self, player: u8, slots: &[(u32, crate::Tile)]) {
        self.movement(
            player,
            slots
                .iter()
                .map(|&(unit, to)| crate::Order::March { unit, to }),
        );
    }

    /// Append resolved slots without disturbing active movement.
    pub fn waypoint(&mut self, player: u8, slots: &[(u32, crate::Tile)]) {
        self.movement(
            player,
            slots
                .iter()
                .map(|&(unit, to)| crate::Order::Waypoint { unit, to }),
        );
    }

    /// Stop selected actors on the next confirmed tick.
    pub fn stop(&mut self, player: u8, ids: &[u32]) {
        self.movement(player, ids.iter().map(|&unit| crate::Order::Stop { unit }));
    }

    /// Only external duels allow red input. Record the resolved destinations.
    fn movement(&mut self, player: u8, orders: impl IntoIterator<Item = crate::Order>) {
        if !self.finished()
            && self.world.map().is_some()
            && (player == 0 || (player == 1 && self.input.scenario == Scenario::Duel))
        {
            self.enqueue(player, orders);
        }
    }

    /// Append local orders to a live, open-ended navigation recording.
    pub fn move_group(&mut self, ids: &[u32], to: crate::Tile) {
        if self.finished() || self.world.map().is_none() {
            return;
        }
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        self.enqueue(
            0,
            ids.into_iter().map(|unit| crate::Order::Move { unit, to }),
        );
    }

    /// Order only owned actors through the same validated move path as the client.
    pub fn direct(&mut self, player: u8, ids: &[u32], to: crate::Tile) {
        if self.input.scenario == Scenario::Duel && player <= 1 && !self.finished() {
            self.enqueue(
                player,
                ids.iter().map(|&unit| crate::Order::Move { unit, to }),
            );
        }
    }

    /// Keep newly inserted orders in canonical player and sequence order.
    fn enqueue(&mut self, player: u8, orders: impl IntoIterator<Item = crate::Order>) {
        let start = self
            .input
            .commands
            .partition_point(|c| (c.tick, c.player) <= (self.world.tick(), player));
        for (index, order) in (start..).zip(orders) {
            let sequence = match index.checked_sub(1).map(|i| &self.input.commands[i]) {
                Some(c) if c.tick == self.world.tick() && c.player == player => {
                    let Some(next) = c.sequence.checked_add(1) else {
                        break;
                    };
                    next
                }
                _ => 0,
            };
            self.input.commands.insert(
                index,
                Command {
                    tick: self.world.tick(),
                    player,
                    sequence,
                    order,
                },
            );
        }
    }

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
            || self.input.ticks != 1800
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

    /// Export the sorted input for independent verification.
    pub fn recording(&self) -> Vec<u8> {
        serde_json::to_vec(&self.input).expect("recording is JSON representable")
    }

    /// True once all scheduled ticks have completed.
    pub fn finished(&self) -> bool {
        self.world.tick() == self.input.ticks
            || self.world.skirmish().is_some_and(|s| s.result.is_some())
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
        let tick = self.world.tick();
        if self.finished() {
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

    /// Keep Rust v1 checkpoints readable with their original checksum.
    fn snapshot_version(&self) -> u8 {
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
        let world: World = if self.world.skirmish().is_some() {
            // Rebuild typed roles and sites from the bounded replay. Never install
            // separately decoded flags, role lists or other untrusted derived state.
            let tick = saved
                .world
                .get("tick")
                .and_then(|v| v.as_u64())
                .filter(|&t| t <= u64::from(self.input.ticks))
                .ok_or(Error::Checkpoint)?;
            let mut reference = Self::parse(&self.recording())?;
            while u64::from(reference.world.tick()) < tick {
                reference.step().ok_or(Error::Checkpoint)?;
            }
            if serde_json::to_value(&reference.world)? != saved.world {
                return Err(Error::Checkpoint);
            }
            reference.world
        } else {
            let decoded: World = serde_json::from_value(saved.world)?;
            if !decoded.valid(&self.world) {
                return Err(Error::Checkpoint);
            }
            decoded
        };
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
}
