//! Faction matches. All timings are logical ticks, all costs are credits.
mod combat;
mod economy;
mod production;
mod repair;
pub(crate) mod transport;
mod victory;

use super::{
    Event, Health, PlayerId, Unit, UnitId, UnitKind, World,
    domain::{Building, BuildingState, Credits, ProductionKind},
};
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

/// Permanent, team-local improvements. Research occupies the ordinary FIFO.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Upgrade {
    Refining,
    Automation,
    Overhaul,
}

/// Products share one FIFO per faction.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Product {
    Converter,
    Factory,
    Scout,
    Striker,
    Turbine,
    Depot,
    Reaper,
    SysTech,
    Glider,
    Lab,
    MacroFactory,
    Seeder,
    Bulwark,
    Radiator,
    Wall,
    ArcTower,
    SolarTower,
    Research(Upgrade),
}

impl Product {
    /// Every structure with a construction preview and a persistent model.
    pub const BUILDINGS: [Self; 9] = [
        Self::Converter,
        Self::Factory,
        Self::Turbine,
        Self::Depot,
        Self::Lab,
        Self::MacroFactory,
        Self::Wall,
        Self::ArcTower,
        Self::SolarTower,
    ];

    /// Defenses are repeatable one-cell sites, identified by position.
    pub fn defense(self) -> bool {
        matches!(self, Self::Wall | Self::ArcTower | Self::SolarTower)
    }

    /// Maximum cardinal distance for automatic defense fire.
    pub fn tower_range(self) -> Option<u8> {
        match self {
            Self::ArcTower => Some(4),
            Self::SolarTower => Some(6),
            _ => None,
        }
    }

    /// Additional sites always need an explicit location.
    pub fn needs_site(self) -> bool {
        self.defense()
            || matches!(
                self,
                Self::Turbine | Self::Depot | Self::Lab | Self::MacroFactory
            )
    }

    /// The advanced page is shared by Series 9 and its temporary stand-ins.
    pub fn advanced(self) -> bool {
        !matches!(
            self,
            Self::Converter | Self::Factory | Self::Scout | Self::Striker
        )
    }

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
    Board { unit: u32, carrier: u32 },
    Unload { carrier: u32 },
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
#[derive(Debug)]
pub struct Side {
    pub faction: Faction,
    pub skill: Option<Difficulty>,
    credits: Credits,
    pub stock: u16,
    pub delivered: u16,
    pub hq: u16,
    pub queue: VecDeque<Job>,
    buildings: Vec<Building>,
    pub(super) upgrades: Vec<Upgrade>,
    pub(super) phase: u32,
    pub cargo: u16,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            faction: Faction::default(),
            skill: None,
            credits: Credits(Faction::default().rules().credits),
            stock: 2400,
            delivered: 0,
            hq: 150,
            queue: VecDeque::new(),
            buildings: vec![],
            upgrades: vec![],
            phase: 0,
            cargo: 0,
        }
    }
}

impl Side {
    /// Spendable balance at the current simulation boundary.
    pub fn credits(&self) -> u16 {
        self.credits.0
    }

    /// All foundations in purchase order, including repeated defenses.
    pub fn buildings(&self) -> impl Iterator<Item = &Building> {
        self.buildings.iter()
    }

    /// Find the first matching foundation. Use buildings() for defenses.
    pub fn building(&self, item: Product) -> Option<&Building> {
        self.buildings
            .iter()
            .find(|b| Product::from(b.site.kind) == item)
    }

    /// Explicit sites keep their original order in the checkpoint format.
    pub(super) fn custom_sites(&self) -> impl Iterator<Item = &Site> {
        self.buildings
            .iter()
            .filter(|b| b.custom)
            .map(Building::site)
    }

    /// A purchase and its cancellation must use exactly the same price.
    pub fn price(&self, item: Product) -> u16 {
        (self.faction.product(item).price * self.skill.unwrap_or_default().settings().1)
            .div_ceil(100)
    }
    /// Round production up to a whole logical tick.
    pub fn duration(&self, item: Product) -> u16 {
        let spec = self.faction.product(item);
        let ticks = (spec.ticks * self.skill.unwrap_or_default().settings().2).div_ceil(100);
        if !matches!(item.kind(), ProductionKind::Mobile(_)) {
            return ticks;
        }
        let ticks = if self.built(Product::Turbine) {
            (ticks * 4).div_ceil(5)
        } else {
            ticks
        };
        if self.upgraded(Upgrade::Automation) {
            (ticks * 3).div_ceil(4)
        } else {
            ticks
        }
    }

    /// The lab's unlocks are permanent and never shared by opposing players.
    pub fn upgraded(&self, tech: Upgrade) -> bool {
        self.upgrades.contains(&tech)
    }

    /// Maximum amount collected on the next visit, independent of cargo already aboard.
    pub fn shipment(&self) -> u16 {
        self.faction.rules().shipment
            + if self.upgraded(Upgrade::Refining) {
                10
            } else {
                0
            }
    }

    /// Health restored per service pulse in range of an operational depot.
    pub fn depot_rate(&self) -> u8 {
        if self.upgraded(Upgrade::Overhaul) {
            4
        } else {
            2
        }
    }

    /// Only completed structures and research satisfy a dependency.
    pub fn built(&self, item: Product) -> bool {
        if let Product::Research(tech) = item {
            return self.upgraded(tech);
        }
        self.buildings
            .iter()
            .any(|b| b.product() == item && b.state == BuildingState::Operational)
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
        if item.advanced() && self.faction == Faction::Relay {
            return Some("Unavailable for Relay");
        }
        if let Product::Research(tech) = item {
            if self.upgraded(tech) {
                return Some("Already researched");
            }
            if self.queue.iter().any(|job| job.product == item) {
                return Some("Research already queued");
            }
        }
        if !item.defense() && self.building(item).is_some() {
            return Some("Site already ordered");
        }
        if let Some(&needed) = spec.requires.iter().find(|&&req| !self.built(req)) {
            return Some(match needed {
                Product::Factory => "Build site 2 first",
                Product::Turbine => "Build a turbine first",
                Product::Depot => "Build a depot first",
                Product::Research(_) => "Research refining first",
                Product::Lab => "Build a lab first",
                Product::MacroFactory => "Build a macro factory",
                _ => "Build site 1 first",
            });
        }
        if self.queue.len() >= 6 {
            return Some("Production queue full");
        }
        (self.credits < Credits(self.price(item))).then_some("Insufficient credits")
    }
}

/// Additional state for faction matches. Numeric IDs are never recycled.
#[derive(Debug)]
pub struct Skirmish {
    pub layout: Deployment,
    pub sides: [Side; 2],
    pub result: Option<Outcome>,
    pub(super) next_id: UnitId,
}

impl Default for Skirmish {
    fn default() -> Self {
        Self {
            layout: Deployment::default(),
            sides: Default::default(),
            result: None,
            next_id: UnitId(3),
        }
    }
}

/// Borrow the three required parts together so individual phases cannot
/// accidentally run against an empty sandbox or a navigation-only map.
struct BattleTick<'a> {
    battle: &'a mut Skirmish,
    units: &'a mut Vec<Unit>,
    field: &'a mut super::navigation::Field,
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
            side.credits = Credits(faction.rules().credits);
        }
        for u in &mut self.units {
            u.health = Health(factions[u.owner as usize].product(u.kind.into()).health);
        }
    }

    /// Present only in matches with production and victory rules.
    pub fn skirmish(&self) -> Option<&Skirmish> {
        self.battle.as_ref()
    }

    /// Split the mutable world once before the match phases.
    fn battle_view(&mut self) -> Option<BattleTick<'_>> {
        Some(BattleTick {
            battle: self.battle.as_mut()?,
            units: &mut self.units,
            field: self.field.as_mut()?,
        })
    }

    /// The order of these transitions is part of the replay contract.
    pub(super) fn battle_tick(&mut self, events: &mut Vec<Event>) {
        if self.scenario == crate::Scenario::Skirmish {
            self.script(events);
        }
        let completed_ticks = self.tick.0 + 1;
        let mut frame = self
            .battle_view()
            .expect("a battle always has a populated map");
        for owner in [PlayerId::Blue, PlayerId::Red] {
            frame.production(owner, events);
        }
        let reserved = frame.battle.reserved();
        frame.move_and_transfer(&reserved, events);
        if completed_ticks.is_multiple_of(5) {
            frame.combat(events);
            frame.service_units();
        }
        frame.field.update(frame.units);
        for (p, side) in frame.battle.sides.iter().enumerate() {
            for b in side.buildings() {
                if b.state == BuildingState::Operational
                    && let Some(r) = b.product().tower_range()
                {
                    frame.field.watch(p, b.site.at, r);
                }
            }
        }
        frame.battle.check_outcome(completed_ticks, events);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scenario;

    #[test]
    fn service_uses_the_strongest_friendly_source_and_never_revives_units() {
        let mut world = World::initial(Scenario::Skirmish, 9);
        world.units[0].position = Tile(7, 11).into();
        world.units[1].position = Tile(9, 11).into();
        for unit in &mut world.units {
            unit.health = Health(5);
        }
        world.units.push(Unit {
            id: UnitId(3),
            owner: PlayerId::Blue,
            kind: UnitKind::SysTech,
            position: Tile(8, 11).into(),
            crossing: None,
            goal: None,
            retries: None,
            pending: Default::default(),
            flight: None,
            boarding: None,
            health: Health(5),
        });
        world.battle_view().unwrap().service_units();
        assert_eq!(
            [1, 2, 3].map(|id| world.health(id)),
            [Some(6), Some(5), Some(5)]
        );
        world.battle.as_mut().unwrap().sides[0]
            .buildings
            .push(Building {
                state: BuildingState::Operational,
                health: None,
                custom: true,
                site: Site {
                    at: Tile(6, 8),
                    kind: crate::BuildingKind::Depot,
                    lane: vec![],
                },
            });
        world.battle_view().unwrap().service_units();
        assert_eq!(
            [1, 2, 3].map(|id| world.health(id)),
            [Some(8), Some(5), Some(7)]
        );
        world.units[0].health = Health(9);
        world.units[2].health = Health(1);
        world.battle_view().unwrap().combat(&mut vec![]);
        world.battle_view().unwrap().service_units();
        assert_eq!(
            [1, 2, 3].map(|id| world.health(id)),
            [Some(10), Some(3), None]
        );
        assert_eq!(world.unit_kind(3), None);
        world.battle.as_mut().unwrap().sides[0]
            .upgrades
            .push(Upgrade::Overhaul);
        world.units[0].health = Health(3);
        world.battle_view().unwrap().service_units();
        assert_eq!(world.health(1), Some(7));
    }
}
