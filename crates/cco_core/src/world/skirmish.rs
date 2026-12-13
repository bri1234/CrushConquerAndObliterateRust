//! Faction matches. All timings are logical ticks, all costs are credits.
use super::{Event, Unit, World};
use crate::{Deployment, Faction, Site, Tile};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Production handicap and thinking interval adapted from the C# difficulty table.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Minimal,
    Low,
    #[default]
    Normal,
    High,
    Extreme,
}

impl Difficulty {
    /// Decision interval rounded up to 200 ms ticks, price and duration percentages.
    pub fn settings(self) -> (u32, u16, u16) {
        match self {
            Self::Minimal => (10, 150, 120),
            Self::Low => (8, 120, 110),
            Self::Normal => (5, 100, 100),
            Self::High => (3, 90, 95),
            Self::Extreme => (2, 75, 85),
        }
    }
}

/// Products share one FIFO per faction.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Product {
    Converter,
    Factory,
    Scout,
    Striker,
}

impl Product {
    /// Unmodified Series 9 price for legacy callers.
    pub fn cost(self) -> u16 {
        Faction::Series9.product(self).price
    }
    /// Unmodified Series 9 build time for legacy callers.
    pub fn ticks(self) -> u16 {
        Faction::Series9.product(self).ticks
    }
}

/// High-level orders shared by human and scripted commanders.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Purchase(Product),
    Place(Product, Tile),
    Cancel,
    Assault,
}

/// Recorded result after simultaneous damage, or at the time limit.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Outcome {
    Winner(u8),
    Draw,
}

/// A prepaid production order, including its remaining work.
#[derive(Debug, Serialize, Deserialize)]
pub struct Job {
    pub product: Product,
    pub remaining: u16,
}

/// Logistics and production state for one commander.
#[derive(Debug, Serialize, Deserialize)]
pub struct Side {
    #[serde(default, skip_serializing_if = "Faction::is_default")]
    pub faction: Faction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<Difficulty>,
    pub credits: u16,
    pub stock: u16,
    pub delivered: u16,
    pub hq: u16,
    pub converter: bool,
    pub factory: bool,
    pub queue: VecDeque<Job>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<Site>,
    phase: u16,
    pub cargo: u16,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            faction: Faction::default(),
            skill: None,
            credits: Faction::default().rules().credits,
            stock: 2400,
            delivered: 0,
            hq: 150,
            converter: false,
            factory: false,
            queue: VecDeque::new(),
            sites: vec![],
            phase: 0,
            cargo: 0,
        }
    }
}

impl Side {
    /// A purchase and its cancellation must use exactly the same price.
    pub fn price(&self, item: Product) -> u16 {
        (self.faction.product(item).price * self.skill.unwrap_or_default().settings().1)
            .div_ceil(100)
    }
    /// Round production up to a whole logical tick.
    pub fn duration(&self, item: Product) -> u16 {
        (self.faction.product(item).ticks * self.skill.unwrap_or_default().settings().2)
            .div_ceil(100)
    }

    /// Two ticks per lane step in either direction and twelve ticks at the endpoints.
    fn lane_steps(&self) -> u16 {
        self.sites
            .iter()
            .find(|s| s.product == Product::Converter)
            .map_or(2, |s| s.lane.len() as u16 - 1)
    }

    /// Dock at the oil field, load a finite batch, return and credit exactly once.
    fn transfer(&mut self, p: u8, events: &mut Vec<Event>) {
        if !self.converter || (self.stock == 0 && self.cargo == 0) {
            return;
        }
        let steps = self.lane_steps();
        self.phase = (self.phase + 1) % (4 * steps + 12);
        if self.phase == 2 * steps + 8 {
            self.cargo = self.stock.min(self.faction.rules().shipment);
            self.stock -= self.cargo;
            events.push(Event::Loaded(p));
        } else if self.phase == 0 {
            self.delivered += self.cargo;
            self.credits += self.cargo;
            events.push(Event::Delivered(p, self.cargo));
            self.cargo = 0;
        }
    }

    /// Completed structures alone satisfy a dependency.
    pub fn built(&self, item: Product) -> bool {
        match item {
            Product::Converter => self.converter,
            Product::Factory => self.factory,
            _ => false,
        }
    }

    /// The script and all four planners use the same legal opening.
    pub fn next_site(&self) -> Option<Product> {
        self.faction
            .rules()
            .opening
            .into_iter()
            .find(|&item| !self.built(item))
    }

    /// Explain disabled build options, including dependencies and duplicates.
    pub fn blocked(&self, item: Product) -> Option<&'static str> {
        let spec = self.faction.product(item);
        if spec.size > 0 && (self.built(item) || self.queue.iter().any(|j| j.product == item)) {
            return Some("Site already ordered");
        }
        if let Some(&needed) = spec.requires.iter().find(|&&req| !self.built(req)) {
            return Some(match needed {
                Product::Factory => "Build site 2 first",
                _ => "Build site 1 first",
            });
        }
        if self.queue.len() >= 6 {
            return Some("Production queue full");
        }
        (self.credits < self.price(item)).then_some("Insufficient credits")
    }
}

/// Additional state for faction matches. Numeric IDs are never recycled.
#[derive(Debug, Serialize, Deserialize)]
pub struct Skirmish {
    #[serde(default, skip_serializing_if = "Deployment::is_default")]
    pub layout: Deployment,
    pub sides: [Side; 2],
    pub result: Option<Outcome>,
    next_id: u32,
    strikers: Vec<u32>,
}

impl Default for Skirmish {
    fn default() -> Self {
        Self {
            layout: Deployment::default(),
            sides: Default::default(),
            result: None,
            next_id: 3,
            strikers: vec![],
        }
    }
}

impl Skirmish {
    /// Which model and combat profile does this mobile actor use?
    pub fn striker(&self, id: u32) -> bool {
        self.strikers.contains(&id)
    }

    /// Resolve a live robot's production role for combat and presentation.
    pub fn unit_product(&self, id: u32) -> Product {
        if self.striker(id) {
            Product::Striker
        } else {
            Product::Scout
        }
    }

    /// Tanker travels in an exclusive service lane and dwells at each end.
    pub fn tanker(&self, p: u8) -> Option<Tile> {
        let side = self.sides.get(p as usize)?;
        if !side.converter {
            return None;
        }
        let steps = side.lane_steps();
        let index = (side.phase.min(4 * steps + 11 - side.phase) / 2).min(steps);
        if let Some(site) = side.sites.iter().find(|s| s.product == Product::Converter) {
            return site.lane.get(index as usize).copied();
        }
        Some(self.layout.lane(p, 4 - index as u8))
    }
}

impl World {
    /// Resolve the deployment once before a duel starts.
    pub(crate) fn populate_duel(&mut self, map: crate::Map) -> Result<(), crate::Error> {
        let layout = map.validate_duel()?;
        self.populate(map);
        self.battle = Some(Skirmish {
            layout,
            ..Default::default()
        });
        Ok(())
    }

    /// Bind seat-specific rules after populating the map and before tick zero.
    pub(crate) fn set_factions(&mut self, factions: [Faction; 2]) {
        for (side, faction) in self.battle.as_mut().unwrap().sides.iter_mut().zip(factions) {
            side.faction = faction;
            side.credits = faction.rules().credits;
        }
        for u in &mut self.units {
            u.health = factions[u.owner as usize].product(Product::Scout).health;
        }
    }

    /// Present only in matches with production and victory rules.
    pub fn skirmish(&self) -> Option<&Skirmish> {
        self.battle.as_ref()
    }

    /// Apply an order using the same economy rules for both players.
    pub(super) fn action(&mut self, p: u8, order: Action, events: &mut Vec<Event>) -> bool {
        let plan = if let Action::Place(item, at) = order {
            let Ok(site) = self.plan_site(p, item, at) else {
                return false;
            };
            Some(site)
        } else {
            None
        };
        let battle = self.battle.as_mut().unwrap();
        let side = &mut battle.sides[p as usize];
        match order {
            Action::Purchase(item) | Action::Place(item, _) => {
                if side.blocked(item).is_some() {
                    return false;
                }
                if let Some(site) = plan {
                    side.sites.push(site);
                }
                side.credits -= side.price(item);
                side.queue.push_back(Job {
                    product: item,
                    remaining: side.duration(item),
                });
                events.push(Event::Ordered(p, item));
            }
            Action::Cancel => {
                let Some(job) = side.queue.pop_back() else {
                    return false;
                };
                side.sites.retain(|s| s.product != job.product);
                side.credits += side.price(job.product);
                events.push(Event::Cancelled(p, job.product));
            }
            Action::Assault => {
                for u in self.units.iter_mut().filter(|u| u.owner == p) {
                    u.retries = None;
                    u.goal = Some(battle.layout.home(1 - p));
                }
            }
        }
        true
    }

    /// Computer commander builds the same economy, then sends regular waves.
    fn script(&mut self, events: &mut Vec<Event>) {
        if self.tick < 40 {
            return;
        }
        let side = &self.battle.as_ref().unwrap().sides[1];
        if side.queue.is_empty() && self.tick.is_multiple_of(10) {
            let item = side.next_site().unwrap_or(Product::Striker);
            if side.blocked(item).is_none() {
                self.action(1, Action::Purchase(item), events);
            }
        }
        if self.tick.is_multiple_of(140) {
            self.action(1, Action::Assault, events);
        }
    }

    /// Finish at most one prepaid order. Wait if every factory exit is occupied.
    fn production(&mut self, p: u8, events: &mut Vec<Event>) {
        let battle = self.battle.as_mut().unwrap();
        let side = &mut battle.sides[p as usize];
        side.transfer(p, events);
        let Some(job) = side.queue.front_mut() else {
            return;
        };
        job.remaining = job.remaining.saturating_sub(1);
        if job.remaining > 0 {
            return;
        }
        let item = job.product;
        let at = if let Some((at, _)) = battle.foundation(p, item) {
            let side = &mut battle.sides[p as usize];
            match item {
                Product::Converter => side.converter = true,
                Product::Factory => side.factory = true,
                _ => unreachable!(),
            }
            at
        } else {
            let reserved = battle.reserved();
            let Some(at) = battle.exits(p).into_iter().find(|t| {
                !reserved.contains(t)
                    && self.field.as_ref().unwrap().map.passable(*t)
                    && !self.units.iter().any(|u| u.position.tile() == *t)
            }) else {
                return;
            };
            let id = battle.next_id;
            battle.next_id += 1;
            if item == Product::Striker {
                battle.strikers.push(id);
            }
            let health = battle.sides[p as usize].faction.product(item).health;
            self.units.push(Unit {
                id,
                owner: p,
                position: at.into(),
                goal: None,
                retries: None,
                health,
            });
            at
        };
        battle.sides[p as usize].queue.pop_front();
        events.push(Event::Ready(p, item, at));
    }

    /// Resolve nearby opponents first. Accumulate damage before removing casualties.
    fn combat(&mut self, events: &mut Vec<Event>) {
        let battle = self.battle.as_mut().unwrap();
        let mut hits = vec![0u16; self.units.len()];
        for actor in &self.units {
            let at = actor.position.tile();
            let role = battle.unit_product(actor.id);
            let amount = battle.sides[actor.owner as usize]
                .faction
                .product(role)
                .damage;
            let enemy = 1 - actor.owner;
            let target = self
                .units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.owner == enemy)
                .map(|(i, u)| (at.distance(u.position.tile()), u.id, i))
                .filter(|(d, _, _)| *d <= 3)
                .min();
            if let Some((_, _, i)) = target {
                hits[i] += amount;
                events.push(Event::Impact(at, self.units[i].position.tile()));
            } else if at.distance(battle.layout.home(enemy)) <= 4 {
                let hp = &mut battle.sides[enemy as usize].hq;
                *hp = hp.saturating_sub(amount);
                events.push(Event::Impact(at, battle.layout.home(enemy)));
            }
        }
        for (u, amount) in self.units.iter_mut().zip(hits) {
            u.health = u.health.saturating_sub(amount.min(255) as u8);
            if u.health == 0 {
                let side = &mut battle.sides[u.owner as usize];
                side.credits += side.faction.salvage(side.factory);
                battle.strikers.retain(|id| *id != u.id);
                events.push(Event::Blast(u.position.tile()));
                events.push(Event::Destroyed(u.id));
            }
        }
        self.units.retain(|u| u.health > 0);
    }

    /// Run logistics, deployment, movement, damage and victory in fixed order.
    pub(super) fn battle_tick(&mut self, events: &mut Vec<Event>) {
        if self.scenario == crate::Scenario::Skirmish {
            self.script(events);
        }
        for p in 0..=1 {
            self.production(p, events);
        }
        let battle = self.battle.as_ref().unwrap();
        self.field
            .as_mut()
            .unwrap()
            .advance(&mut self.units, &battle.reserved());
        if (self.tick + 1).is_multiple_of(5) {
            self.combat(events);
        }
        self.field.as_mut().unwrap().update(&self.units);
        let battle = self.battle.as_mut().unwrap();
        let [a, b] = &battle.sides;
        if a.hq == 0 || b.hq == 0 || self.tick + 1 >= 1800 {
            for p in 0..=1 {
                if battle.sides[p as usize].hq == 0 {
                    events.push(Event::Blast(battle.layout.home(p)));
                }
            }
            let outcome = match a.hq.cmp(&b.hq) {
                std::cmp::Ordering::Greater => Outcome::Winner(0),
                std::cmp::Ordering::Less => Outcome::Winner(1),
                std::cmp::Ordering::Equal => Outcome::Draw,
            };
            battle.result = Some(outcome);
            events.push(Event::Finished(outcome));
        }
    }
}
