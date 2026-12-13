//! Faction rules. Product roles and player seats are independent of faction identity.
//! Costs, hit points and five-Hz work durations use integers only.
use crate::{Product, Upgrade};
use serde::{Deserialize, Serialize};

/// Stable recording names. Relay is a synthetic integration faction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Faction {
    #[default]
    #[serde(rename = "series9")]
    Series9,
    Survivors,
    Mutants,
    Relay,
}

/// The default pairing preserves existing solo, tournament and network formats.
pub const MIRROR: [Faction; 2] = [Faction::Series9; 2];

/// Construction and production rules for a shared command role.
pub struct Blueprint {
    pub name: &'static str,
    pub price: u16,
    pub ticks: u16,
    pub requires: &'static [Product],
    /// Square foundation edge in tiles, zero for mobile products.
    pub size: u8,
    pub health: u8,
    pub damage: u16,
}

/// The opening lists the two sites in dependency order, independent of hotkeys.
pub struct Rules {
    pub name: &'static str,
    pub opening: [Product; 2],
    pub credits: u16,
    pub shipment: u16,
    converter: Blueprint,
    factory: Blueprint,
    scout: Blueprint,
    striker: Blueprint,
}

/// Sites have no separate combat health in the Basin rules.
const fn site(
    name: &'static str,
    price: u16,
    ticks: u16,
    size: u8,
    requires: &'static [Product],
) -> Blueprint {
    Blueprint {
        name,
        price,
        ticks,
        requires,
        size,
        health: 0,
        damage: 0,
    }
}

/// Mobile products share a factory exit and occupy one tile.
const fn mobile(
    name: &'static str,
    price: u16,
    ticks: u16,
    health: u8,
    damage: u16,
    requires: &'static [Product],
) -> Blueprint {
    Blueprint {
        name,
        price,
        ticks,
        requires,
        size: 0,
        health,
        damage,
    }
}

use Product::{
    Bulwark, Converter, Depot, Factory, Glider, Lab, MacroFactory, Radiator, Reaper, Scout, Seeder,
    Striker, SysTech, Turbine,
};

/// Prices and timings for the expanded project roster. Site dependencies
/// are evaluated at order time, including mobile production bonuses.
const TURBINE: Blueprint = site("Turbine", 65, 15, 1, &[Converter]);
const DEPOT: Blueprint = site("Depot", 80, 20, 2, &[Factory]);
const REAPER: Blueprint = mobile("Reaper", 95, 22, 32, 7, &[Factory, Turbine]);
const GLIDER: Blueprint = mobile("Glider", 100, 20, 28, 0, &[Factory]);
const TECH: Blueprint = mobile("SysTech", 45, 13, 12, 0, &[Factory, Depot]);

const LAB: Blueprint = site("Lab", 60, 16, 2, &[Converter]);
const MACRO: Blueprint = site("Macro factory", 105, 24, 2, &[Factory]);
const SEEDER: Blueprint = mobile("Seeder", 25, 7, 9, 2, &[Factory, Lab]);
const BULWARK: Blueprint = mobile("Bulwark", 110, 26, 48, 8, &[MacroFactory]);
const RADIATOR: Blueprint = mobile("Radiator", 75, 17, 18, 6, &[MacroFactory, Lab]);

// Research jobs have no footprint and complete at the lab.
const REFINING: Blueprint = site("Refining", 60, 20, 0, &[Lab, Converter]);
const AUTOMATION: Blueprint = site(
    "Automation",
    85,
    24,
    0,
    &[Lab, Factory, Product::Research(Upgrade::Refining)],
);
const OVERHAUL: Blueprint = site(
    "Overhaul",
    70,
    18,
    0,
    &[Lab, Depot, Product::Research(Upgrade::Refining)],
);

const WALL: Blueprint = Blueprint {
    health: 32,
    ..site("Wall", 15, 4, 1, &[Converter])
};
const ARC: Blueprint = Blueprint {
    health: 25,
    damage: 5,
    ..site("Arc tower", 55, 14, 1, &[Factory])
};
const SOLAR: Blueprint = Blueprint {
    health: 18,
    damage: 3,
    ..site("Solar tower", 75, 17, 1, &[Lab, Turbine])
};

/// Original M4 values, including the production sequence used by the script.
const SERIES9: Rules = Rules {
    name: "Series 9",
    opening: [Converter, Factory],
    credits: 240,
    shipment: 40,
    converter: site("Converter", 80, 15, 2, &[]),
    factory: site("Factory", 100, 20, 2, &[Converter]),
    scout: mobile("Scout", 30, 8, 10, 2, &[Factory]),
    striker: mobile("Striker", 60, 15, 24, 5, &[Factory]),
};

/// Temporary gameplay defaults while the two original rosters are being authored.
static SURVIVORS: Rules = Rules {
    name: "Survivors",
    ..SERIES9
};
static MUTANTS: Rules = Rules {
    name: "Mutants",
    ..SERIES9
};

/// Test a factory-first economy, a compact pump and independent unit profiles.
static RELAY: Rules = Rules {
    name: "Relay (test)",
    opening: [Factory, Converter],
    credits: 220,
    shipment: 32,
    converter: site("Pump", 65, 12, 1, &[Factory]),
    factory: site("Works", 80, 18, 2, &[]),
    scout: mobile("Skimmer", 28, 7, 12, 2, &[Factory]),
    striker: mobile("Crawler", 54, 13, 22, 5, &[Factory, Converter]),
};

impl Faction {
    /// Playable choices in menu order.
    pub const ALL: [Self; 4] = [Self::Series9, Self::Survivors, Self::Mutants, Self::Relay];

    /// Parse the same stable identifiers as the recording format.
    pub fn parse(name: &str) -> Result<Self, &'static str> {
        match name {
            "series9" => Ok(Self::Series9),
            "survivors" => Ok(Self::Survivors),
            "mutants" => Ok(Self::Mutants),
            "relay" => Ok(Self::Relay),
            _ => Err("expected series9, survivors, mutants or relay"),
        }
    }

    /// Omit the historical default from serialized state to preserve hashes.
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::Series9
    }

    /// Select authoritative rules without consulting presentation assets.
    pub fn rules(self) -> &'static Rules {
        match self {
            Self::Series9 => &SERIES9,
            Self::Survivors => &SURVIVORS,
            Self::Mutants => &MUTANTS,
            Self::Relay => &RELAY,
        }
    }

    /// Look up a shared command in this faction's production catalog.
    pub fn product(self, item: Product) -> &'static Blueprint {
        let r = self.rules();
        match item {
            Converter => &r.converter,
            Factory => &r.factory,
            Scout => &r.scout,
            Striker => &r.striker,
            Turbine => &TURBINE,
            Depot => &DEPOT,
            Reaper => &REAPER,
            SysTech => &TECH,
            Glider => &GLIDER,
            Product::Research(Upgrade::Refining) => &REFINING,
            Product::Research(Upgrade::Automation) => &AUTOMATION,
            Product::Research(Upgrade::Overhaul) => &OVERHAUL,
            Product::Wall => &WALL,
            Product::ArcTower => &ARC,
            Product::SolarTower => &SOLAR,
            Lab => &LAB,
            MacroFactory => &MACRO,
            Seeder => &SEEDER,
            Bulwark => &BULWARK,
            Radiator => &RADIATOR,
        }
    }

    /// Relay recycles a fraction of a lost robot's chassis when its works is online.
    pub(crate) fn salvage(self, works: bool) -> u16 {
        match self {
            Self::Relay if works => 5,
            _ => 0,
        }
    }
}
