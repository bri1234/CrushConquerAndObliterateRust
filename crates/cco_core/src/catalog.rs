//! Stable order names and product roles shared by all factions.
use crate::{BuildingKind, Faction, UnitKind};
use serde::{Deserialize, Serialize};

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

    /// Defenses are repeatable one-cell sites with independent health.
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

impl UnitKind {
    /// Provisional costs for the Rust roster. Aircraft cannot board aircraft.
    pub fn places(self) -> Option<u8> {
        match self {
            Self::SysTech | Self::Seeder => Some(1),
            Self::Bulwark => Some(6),
            Self::Radiator => Some(4),
            Self::Scout => Some(3),
            Self::Striker => Some(4),
            Self::Reaper => Some(5),
            Self::Glider => None,
        }
    }
}

/// The outcome of a prepaid order. Each mobile role names its deployment site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductionKind {
    Structure(BuildingKind),
    Mobile {
        kind: UnitKind,
        producer: BuildingKind,
    },
    Research(Upgrade),
}
