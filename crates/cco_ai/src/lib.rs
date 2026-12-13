//! Deterministic Basin commanders. Decisions become ordinary recorded commands.
mod analysis;
pub use analysis::Analysis;
use cco_core::{Action, Difficulty, Map, Product, Replay, Side, Tile};
use serde::{Deserialize, Serialize};

/// Strategy families available in both the client and the training tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bot {
    Neon,
    Argon,
    Helium,
    Xenon,
}
pub const BOTS: [Bot; 4] = [Bot::Neon, Bot::Argon, Bot::Helium, Bot::Xenon];
pub const LEVELS: [Difficulty; 5] = [
    Difficulty::Minimal,
    Difficulty::Low,
    Difficulty::Normal,
    Difficulty::High,
    Difficulty::Extreme,
];

/// Tunable production and deployment parameters.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub bot: Bot,
    pub wave: u8,
    pub interval: u32,
    pub scout_every: u8,
}

impl Profile {
    /// Validate a profile exported by the parameter search.
    pub fn validate(self) -> Result<Self, &'static str> {
        if !(1..=12).contains(&self.wave)
            || !(10..=300).contains(&self.interval)
            || self.scout_every > 16
        {
            return Err("invalid profile parameters");
        }
        Ok(self)
    }
}

impl From<Bot> for Profile {
    fn from(bot: Bot) -> Self {
        let (wave, interval, scout_every) = match bot {
            Bot::Neon => (3, 60, 3),
            Bot::Argon => (4, 80, 0),
            Bot::Helium => (3, 65, 2),
            Bot::Xenon => (2, 35, 0),
        };
        Self {
            bot,
            wave,
            interval,
            scout_every,
        }
    }
}

/// A decision trace contains only information available to the deciding player.
#[derive(Debug, Serialize)]
pub struct Decision {
    pub tick: u32,
    pub player: u8,
    pub bot: Bot,
    pub credits: u16,
    pub income_pending: u16,
    pub units: usize,
    pub contacts: usize,
    pub product: Option<Product>,
    pub maneuver: &'static str,
    pub destination: Option<Tile>,
    pub reason: &'static str,
}

/// Stateful planner for one player. Its emitted orders are sufficient for replay.
pub struct Commander {
    player: u8,
    profile: Profile,
    terrain: Analysis,
    next_wave: u32,
    phase: u32,
    produced: u32,
}

/// Prioritize prerequisite sites, then evaluate affordable composition choices.
fn build(
    side: &Side,
    plan: Profile,
    terrain: Analysis,
    produced: u32,
    threat: bool,
) -> (Option<Product>, &'static str) {
    if !side.queue.is_empty() {
        return (None, "producer busy");
    }
    let (item, why) = if let Some(site) = side.next_site() {
        if !terrain.pads[usize::from(site == Product::Factory)] {
            return (None, "blocked site");
        }
        (
            site,
            if site == Product::Converter {
                "establish income"
            } else {
                "unlock production"
            },
        )
    } else if (plan.bot == Bot::Neon && (threat || terrain.narrow)) || plan.scout_every == 0 {
        (Product::Striker, "concentrate strength")
    } else if (produced + 1).is_multiple_of(u32::from(plan.scout_every)) {
        (Product::Scout, "maintain mobile screen")
    } else {
        (Product::Striker, "build combat group")
    };
    if side.blocked(item).is_none() {
        return (Some(item), why);
    }
    if side.built(cco_core::Product::Factory)
        && side.credits() + side.cargo < side.price(item)
        && (threat || side.stock == 0)
        && side.blocked(Product::Scout).is_none()
    {
        return (Some(Product::Scout), "affordable reinforcement");
    }
    (None, "reserve credits for next order")
}

impl Commander {
    /// Stagger attack timing by seed without reading the wall clock or a global RNG.
    pub fn new(map: &Map, seed: u64, player: u8, profile: Profile) -> Result<Self, &'static str> {
        Self::for_factions(map, seed, player, profile, cco_core::MIRROR)
    }

    /// Initialize a planner for the same roster pairing as the simulation.
    pub fn for_factions(
        map: &Map,
        seed: u64,
        player: u8,
        profile: Profile,
        factions: [cco_core::Faction; 2],
    ) -> Result<Self, &'static str> {
        let terrain = Analysis::for_factions(map, player, factions)?;
        let phase = (seed.wrapping_mul(0x9e3779b97f4a7c15) >> 60) as u32;
        Ok(Self {
            player,
            profile: profile.validate()?,
            terrain,
            next_wave: 0,
            phase,
            produced: 0,
        })
    }

    /// Think at the configured cadence using own economy and current contacts.
    pub fn think(&mut self, game: &mut Replay) -> Option<Decision> {
        let p = self.player;
        let w = game.world();
        let s = &w.skirmish()?.sides[p as usize];
        let skill = s.skill?;
        let tick = w.tick();
        if game.finished() || !tick.is_multiple_of(skill.settings().0) {
            return None;
        }
        let mut ids = Vec::new();
        let mut seen = Vec::new();
        for c in w.contacts(p) {
            if c.owner == p {
                ids.push(c.id)
            } else {
                seen.push(c.at)
            }
        }
        let home = self.terrain.home;
        let closest = seen
            .iter()
            .min_by_key(|&&t| analysis::distance(home, t))
            .copied();
        let danger = closest.is_some_and(|t| analysis::distance(home, t) <= 5);
        let (product, reason) = build(s, self.profile, self.terrain, self.produced, danger);
        let mut trace = Decision {
            tick,
            player: p,
            bot: self.profile.bot,
            credits: s.credits(),
            income_pending: s.cargo,
            units: ids.len(),
            contacts: seen.len(),
            product,
            maneuver: "hold",
            destination: None,
            reason,
        };
        let earliest = match skill {
            Difficulty::Minimal => 220,
            Difficulty::Low => 140,
            _ => 25,
        } + self.phase;
        let size = self.profile.wave as usize;
        let wave = match self.profile.bot {
            Bot::Neon if danger => size.saturating_sub(1).max(1),
            Bot::Argon if self.terrain.distance > 12 => size + 1,
            _ => size,
        };
        let can_attack = tick >= earliest
            && tick >= self.next_wave
            && !ids.is_empty()
            && (ids.len() >= wave || tick > 300);
        if let Some(item) = product {
            game.issue(p, Action::Purchase(item));
            if matches!(item, Product::Scout | Product::Striker) {
                self.produced += 1;
            }
        }
        if danger && matches!(self.profile.bot, Bot::Helium | Bot::Argon) && !ids.is_empty() {
            let target = closest.unwrap();
            let defenders = if self.profile.bot == Bot::Helium {
                ids.len()
            } else {
                ids.len().min(2)
            };
            game.direct(p, &ids[..defenders], target);
            trace.maneuver = "intercept";
            trace.destination = Some(target);
        } else if can_attack {
            game.issue(p, Action::Assault);
            self.next_wave = tick + self.profile.interval + self.phase;
            trace.maneuver = "assault";
        }
        Some(trace)
    }
}
pub mod league;
