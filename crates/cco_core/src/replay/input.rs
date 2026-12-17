//! Version and scenario checks shared by loaded recordings and live sessions.
use super::{Error, Input, REPLAY_VERSION, RULESET_VERSION, Replay};
use crate::{BATTLE_TICKS, Faction, MIRROR, Scenario, World};

/// Upper bound for non-battle recordings and live navigation.
const MAX_TICKS: u32 = 1_000_000;

impl Input {
    /// Build tick zero without re-decoding or sorting the command stream.
    pub(super) fn starting_world(&self) -> Result<World, Error> {
        let mut world = World::initial(self.scenario, self.seed);
        if self.scenario == Scenario::Duel {
            if self.ticks > BATTLE_TICKS {
                return Err(Error::Schedule("duel exceeds tick limit"));
            }
            let map = self
                .map
                .as_ref()
                .ok_or(Error::Schedule("missing duel map"))?;
            world.populate_duel(map.clone())?;
            world.set_levels(self.levels.ok_or(Error::Schedule("missing difficulty"))?);
        } else if self.levels.is_some() {
            return Err(Error::Schedule("unexpected difficulty"));
        } else if self.scenario == Scenario::Navigation {
            let map = self
                .map
                .clone()
                .unwrap_or_else(|| crate::Map::generate(self.seed));
            map.validate()?;
            world.populate(map);
        } else if self.map.is_some() {
            return Err(Error::Schedule("unexpected map"));
        }
        if let Some(pair) = self.factions {
            if !matches!(self.scenario, Scenario::Duel | Scenario::Skirmish) {
                return Err(Error::Schedule("factions require a skirmish or duel"));
            }
            world.set_factions(pair);
        }
        world.set_subcells(self.version == REPLAY_VERSION);
        Ok(world)
    }
}

impl Replay {
    /// Read v1 through v4 recordings. Reject duplicate keys regardless of arrival order.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        Self::from_input(serde_json::from_slice(bytes)?)
    }

    /// Establish the same validated tick zero for file and in-memory input.
    fn from_input(mut input: Input) -> Result<Self, Error> {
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
        if !(1..=MAX_TICKS).contains(&input.ticks) {
            return Err(Error::Schedule("invalid duration"));
        }
        input.canonicalize_commands()?;
        if input.scenario == Scenario::Skirmish
            && (input.ticks > BATTLE_TICKS || input.commands.iter().any(|c| c.player != 0))
        {
            return Err(Error::Schedule(
                "invalid skirmish duration or scripted player input",
            ));
        }
        let world = input.starting_world()?;
        Ok(Self { world, input })
    }

    /// Start interactive play on a validated map and embed it in future recordings.
    pub fn battlefield(map: crate::Map, seed: u64) -> Result<Self, Error> {
        Self::from_input(Input {
            version: REPLAY_VERSION,
            ruleset: Some(RULESET_VERSION),
            factions: None,
            seed,
            scenario: Scenario::Navigation,
            ticks: MAX_TICKS,
            commands: vec![],
            map: Some(map),
            levels: None,
        })
    }

    /// Start a match with two external controllers. All decisions become replay input.
    pub fn duel(map: crate::Map, seed: u64, levels: [crate::Difficulty; 2]) -> Result<Self, Error> {
        Self::from_input(Input {
            version: REPLAY_VERSION,
            ruleset: Some(RULESET_VERSION),
            factions: Some(MIRROR),
            seed,
            scenario: Scenario::Duel,
            ticks: BATTLE_TICKS,
            commands: vec![],
            map: Some(map),
            levels: Some(levels),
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
            BATTLE_TICKS
        } else {
            MAX_TICKS
        };
        Self::from_input(self.input).expect("validated starting state")
    }
}
