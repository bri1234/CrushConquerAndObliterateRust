//! Faction rules. Product roles and player seats are independent of faction identity.
//! Costs, hit points and five-Hz work durations use integers only.
use crate::{BuildingKind, Product, ProductionKind, UnitKind, Upgrade};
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
    pub production: ProductionKind,
    /// Other required structures and upgrades, after the producer.
    additional: &'static [Product],
    /// Square foundation edge in tiles, zero for units and research.
    pub size: u8,
    pub health: u8,
    pub damage: u16,
}

impl Blueprint {
    /// The operational building that handles this order, if any.
    pub fn producer(&self) -> Option<BuildingKind> {
        match self.production {
            ProductionKind::Structure(_) => None,
            ProductionKind::Mobile { producer, .. } => Some(producer),
            ProductionKind::Research(_) => Some(BuildingKind::Lab),
        }
    }

    /// Check the producer first to preserve the order of reported failures.
    pub fn prerequisites(&self) -> impl Iterator<Item = Product> + '_ {
        self.producer()
            .map(Product::from)
            .into_iter()
            .chain(self.additional.iter().copied())
    }

    /// Attach unlocks beyond the producer without listing the producer twice.
    const fn requiring(mut self, additional: &'static [Product]) -> Self {
        self.additional = additional;
        self
    }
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

/// Buildings reserve a square foundation at purchase time.
const fn site(
    kind: BuildingKind,
    name: &'static str,
    price: u16,
    ticks: u16,
    size: u8,
) -> Blueprint {
    Blueprint {
        name,
        price,
        ticks,
        size,
        production: ProductionKind::Structure(kind),
        additional: &[],
        health: 0,
        damage: 0,
    }
}

/// The producer supplies both the unlock condition and the deployment perimeter.
const fn mobile(
    kind: UnitKind,
    producer: BuildingKind,
    name: &'static str,
    price: u16,
    ticks: u16,
    health: u8,
    damage: u16,
) -> Blueprint {
    Blueprint {
        name,
        price,
        ticks,
        health,
        damage,
        production: ProductionKind::Mobile { kind, producer },
        additional: &[],
        size: 0,
    }
}

/// Research occupies the ordinary queue and finishes at the lab.
const fn research(tech: Upgrade, name: &'static str, price: u16, ticks: u16) -> Blueprint {
    Blueprint {
        name,
        price,
        ticks,
        production: ProductionKind::Research(tech),
        additional: &[],
        size: 0,
        health: 0,
        damage: 0,
    }
}

use Product::{
    Bulwark, Converter, Depot, Factory, Glider, Lab, MacroFactory, Radiator, Reaper, Scout, Seeder,
    Striker, SysTech, Turbine,
};

/// Prices and timings for the expanded project roster. Site dependencies
/// are evaluated at order time, including mobile production bonuses.
const TURBINE: Blueprint =
    site(BuildingKind::Turbine, "Turbine", 65, 15, 1).requiring(&[Converter]);
const DEPOT: Blueprint = site(BuildingKind::Depot, "Depot", 80, 20, 2).requiring(&[Factory]);
const REAPER: Blueprint = mobile(
    UnitKind::Reaper,
    BuildingKind::Factory,
    "Reaper",
    95,
    22,
    32,
    7,
)
.requiring(&[Turbine]);
const GLIDER: Blueprint = mobile(
    UnitKind::Glider,
    BuildingKind::Factory,
    "Glider",
    100,
    20,
    28,
    0,
);
const TECH: Blueprint = mobile(
    UnitKind::SysTech,
    BuildingKind::Factory,
    "SysTech",
    45,
    13,
    12,
    0,
)
.requiring(&[Depot]);

const LAB: Blueprint = site(BuildingKind::Lab, "Lab", 60, 16, 2).requiring(&[Converter]);
const MACRO: Blueprint =
    site(BuildingKind::MacroFactory, "Macro factory", 105, 24, 2).requiring(&[Factory]);
const SEEDER: Blueprint = mobile(
    UnitKind::Seeder,
    BuildingKind::Factory,
    "Seeder",
    25,
    7,
    9,
    2,
)
.requiring(&[Lab]);
const BULWARK: Blueprint = mobile(
    UnitKind::Bulwark,
    BuildingKind::MacroFactory,
    "Bulwark",
    110,
    26,
    48,
    8,
);
const RADIATOR: Blueprint = mobile(
    UnitKind::Radiator,
    BuildingKind::MacroFactory,
    "Radiator",
    75,
    17,
    18,
    6,
)
.requiring(&[Lab]);

const REFINING: Blueprint = research(Upgrade::Refining, "Refining", 60, 20).requiring(&[Converter]);
const AUTOMATION: Blueprint = research(Upgrade::Automation, "Automation", 85, 24)
    .requiring(&[Factory, Product::Research(Upgrade::Refining)]);
const OVERHAUL: Blueprint = research(Upgrade::Overhaul, "Overhaul", 70, 18)
    .requiring(&[Depot, Product::Research(Upgrade::Refining)]);

const WALL: Blueprint = Blueprint {
    health: 32,
    ..site(BuildingKind::Wall, "Wall", 15, 4, 1).requiring(&[Converter])
};
const ARC: Blueprint = Blueprint {
    health: 25,
    damage: 5,
    ..site(BuildingKind::ArcTower, "Arc tower", 55, 14, 1).requiring(&[Factory])
};
const SOLAR: Blueprint = Blueprint {
    health: 18,
    damage: 3,
    ..site(BuildingKind::SolarTower, "Solar tower", 75, 17, 1).requiring(&[Lab, Turbine])
};

/// Original M4 values, including the production sequence used by the script.
const SERIES9: Rules = Rules {
    name: "Series 9",
    opening: [Converter, Factory],
    credits: 240,
    shipment: 40,
    converter: site(BuildingKind::Converter, "Converter", 80, 15, 2),
    factory: site(BuildingKind::Factory, "Factory", 100, 20, 2).requiring(&[Converter]),
    scout: mobile(
        UnitKind::Scout,
        BuildingKind::Factory,
        "Scout",
        30,
        8,
        10,
        2,
    ),
    striker: mobile(
        UnitKind::Striker,
        BuildingKind::Factory,
        "Striker",
        60,
        15,
        24,
        5,
    ),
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
    converter: site(BuildingKind::Converter, "Pump", 65, 12, 1).requiring(&[Factory]),
    factory: site(BuildingKind::Factory, "Works", 80, 18, 2),
    scout: mobile(
        UnitKind::Scout,
        BuildingKind::Factory,
        "Skimmer",
        28,
        7,
        12,
        2,
    ),
    striker: mobile(
        UnitKind::Striker,
        BuildingKind::Factory,
        "Crawler",
        54,
        13,
        22,
        5,
    )
    .requiring(&[Converter]),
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
