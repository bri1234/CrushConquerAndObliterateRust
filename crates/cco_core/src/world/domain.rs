//! Typed identities, amounts and mutually exclusive production roles.
use crate::{Product, Site};
use serde::{Deserialize, Serialize};

/// Stable identity, never reused after a unit is removed.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct UnitId(pub u32);

/// The two legal seats. Reject invalid owners when reading a checkpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(super) enum PlayerId {
    Blue,
    Red,
}

impl TryFrom<u8> for PlayerId {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Blue),
            1 => Ok(Self::Red),
            _ => Err("unknown seat"),
        }
    }
}

impl From<PlayerId> for u8 {
    fn from(value: PlayerId) -> Self {
        value as u8
    }
}

impl PlayerId {
    /// Return the only other seat.
    pub fn opponent(self) -> Self {
        match self {
            Self::Blue => Self::Red,
            Self::Red => Self::Blue,
        }
    }
}

/// A simulation boundary, counted from zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Tick(pub u32);

/// Spendable resources, independent of oil awaiting delivery.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub(super) struct Credits(pub u16);

/// A unit's remaining hit points.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Health(pub u8);

impl Health {
    /// Apply simultaneous damage without underflow.
    pub fn damage(&mut self, amount: u16) {
        self.0 = u16::from(self.0).saturating_sub(amount) as u8;
    }

    /// Surviving units cannot exceed their original health.
    pub fn repair(&mut self, amount: u8, limit: u8) {
        if self.0 > 0 {
            self.0 = self.0.saturating_add(amount).min(limit);
        }
    }
}

/// Mobile roles only. Baseline scenarios start with scouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    #[default]
    Scout,
    Striker,
    Reaper,
    SysTech,
    Glider,
    Seeder,
    Bulwark,
    Radiator,
}

/// A unit order can never occupy a building site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingKind {
    Converter,
    Factory,
    Turbine,
    Depot,
    Lab,
    MacroFactory,
    Wall,
    ArcTower,
    SolarTower,
}

impl From<UnitKind> for Product {
    fn from(kind: UnitKind) -> Self {
        match kind {
            UnitKind::Scout => Self::Scout,
            UnitKind::Striker => Self::Striker,
            UnitKind::Reaper => Self::Reaper,
            UnitKind::SysTech => Self::SysTech,
            UnitKind::Glider => Self::Glider,
            UnitKind::Seeder => Self::Seeder,
            UnitKind::Bulwark => Self::Bulwark,
            UnitKind::Radiator => Self::Radiator,
        }
    }
}

impl From<BuildingKind> for Product {
    fn from(kind: BuildingKind) -> Self {
        match kind {
            BuildingKind::Converter => Self::Converter,
            BuildingKind::Factory => Self::Factory,
            BuildingKind::Turbine => Self::Turbine,
            BuildingKind::Depot => Self::Depot,
            BuildingKind::Lab => Self::Lab,
            BuildingKind::MacroFactory => Self::MacroFactory,
            BuildingKind::Wall => Self::Wall,
            BuildingKind::ArcTower => Self::ArcTower,
            BuildingKind::SolarTower => Self::SolarTower,
        }
    }
}

/// Split the public order vocabulary once at the production boundary.
pub(super) enum ProductionKind {
    Mobile(UnitKind),
    Structure(BuildingKind),
    Research(super::skirmish::Upgrade),
}

impl Product {
    /// An exhaustive match keeps future roles from silently becoming scouts.
    pub(super) fn kind(self) -> ProductionKind {
        use ProductionKind::{Mobile, Structure};
        match self {
            Self::Research(tech) => ProductionKind::Research(tech),
            Self::Scout => Mobile(UnitKind::Scout),
            Self::Striker => Mobile(UnitKind::Striker),
            Self::Reaper => Mobile(UnitKind::Reaper),
            Self::SysTech => Mobile(UnitKind::SysTech),
            Self::Glider => Mobile(UnitKind::Glider),
            Self::Seeder => Mobile(UnitKind::Seeder),
            Self::Bulwark => Mobile(UnitKind::Bulwark),
            Self::Radiator => Mobile(UnitKind::Radiator),
            Self::Converter => Structure(BuildingKind::Converter),
            Self::Factory => Structure(BuildingKind::Factory),
            Self::Turbine => Structure(BuildingKind::Turbine),
            Self::Depot => Structure(BuildingKind::Depot),
            Self::Lab => Structure(BuildingKind::Lab),
            Self::MacroFactory => Structure(BuildingKind::MacroFactory),
            Self::Wall => Structure(BuildingKind::Wall),
            Self::ArcTower => Structure(BuildingKind::ArcTower),
            Self::SolarTower => Structure(BuildingKind::SolarTower),
        }
    }
}

/// The queue owns the remaining work, so it cannot diverge from a second timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildingState {
    UnderConstruction,
    Operational,
}

/// Ownership follows the containing side. Defenses are identified by their tile.
#[derive(Debug)]
pub struct Building {
    pub(super) site: Site,
    pub(super) state: BuildingState,
    pub(super) custom: bool,
    pub(super) health: Option<Health>,
}

impl Building {
    /// Production identifier of this site, independent of other sites of its kind.
    pub fn product(&self) -> Product {
        self.site.kind.into()
    }

    /// Only operational defenses have separate hit points.
    pub fn health(&self) -> Option<u8> {
        self.health.map(|h| h.0)
    }

    /// Position, type and optional supply lane of this structure.
    pub fn site(&self) -> &Site {
        &self.site
    }

    /// Current construction status.
    pub fn state(&self) -> BuildingState {
        self.state
    }
}
