//! Stable v1–v4 checkpoint and hash representation. Only this boundary
//! projects the runtime model back to historical flags and role lists.
use super::{Scenario, Tick, Tile, Unit, UnitId, UnitKind, World, navigation::Field};
use crate::{Deployment, Difficulty, Faction, Job, Outcome, Product, Side, Site};
use serde::{Serialize, Serializer};
use std::collections::VecDeque;

/// Preserve the original field order and omit absent optional fields.
#[derive(Serialize)]
struct Frame<'a> {
    seed: u64,
    scenario: Scenario,
    tick: Tick,
    units: &'a [Unit],
    buildings: &'a [Tile],
    credits: u16,
    deposit: u8,
    cargo: u8,
    delivered: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'a Field>,
    #[serde(skip_serializing_if = "Option::is_none")]
    battle: Option<MatchRecord<'a>>,
}

/// The original format listed mobile roles separately, in creation order.
#[derive(Serialize)]
struct MatchRecord<'a> {
    #[serde(skip_serializing_if = "Deployment::is_default")]
    layout: Deployment,
    sides: [SideRecord<'a>; 2],
    result: Option<Outcome>,
    next_id: UnitId,
    strikers: Vec<UnitId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    specialists: Vec<(UnitId, Product)>,
}

/// Default pads used flags. Only explicitly placed sites had coordinates.
#[derive(Serialize)]
struct SideRecord<'a> {
    #[serde(skip_serializing_if = "Faction::is_default")]
    faction: Faction,
    #[serde(skip_serializing_if = "Option::is_none")]
    skill: Option<Difficulty>,
    credits: u16,
    stock: u16,
    delivered: u16,
    hq: u16,
    converter: bool,
    factory: bool,
    // Job serializes product and remaining work only. Replay restores the IDs.
    queue: &'a VecDeque<Job>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sites: Vec<&'a Site>,
    phase: u32,
    cargo: u16,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    upgrades: &'a Vec<crate::Upgrade>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    defenses: Vec<(Tile, u8)>,
}

impl<'a> From<&'a Side> for SideRecord<'a> {
    fn from(s: &'a Side) -> Self {
        Self {
            faction: s.faction,
            skill: s.skill,
            credits: s.credits(),
            stock: s.stock,
            delivered: s.delivered,
            hq: s.hq,
            converter: s.built(Product::Converter),
            factory: s.built(Product::Factory),
            queue: &s.queue,
            sites: s.custom_sites().collect(),
            phase: s.phase,
            cargo: s.cargo,
            upgrades: &s.upgrades,
            defenses: s
                .buildings()
                .filter_map(|b| Some((b.site().at, b.health()?)))
                .collect(),
        }
    }
}

impl Serialize for World {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let battle = self.battle.as_ref().map(|b| {
            let mut strikers = Vec::new();
            let mut specialists = Vec::new();
            for u in &self.units {
                match u.kind {
                    UnitKind::Scout => {}
                    UnitKind::Striker => strikers.push(u.id),
                    UnitKind::Reaper
                    | UnitKind::SysTech
                    | UnitKind::Glider
                    | UnitKind::Seeder
                    | UnitKind::Bulwark
                    | UnitKind::Radiator => specialists.push((u.id, u.kind.into())),
                }
            }
            MatchRecord {
                layout: b.layout,
                sides: b.sides.each_ref().map(SideRecord::from),
                result: b.result,
                next_id: b.next_id,
                strikers,
                specialists,
            }
        });
        Frame {
            seed: self.seed,
            scenario: self.scenario,
            tick: self.tick,
            units: &self.units,
            buildings: &self.buildings,
            credits: self.credits,
            deposit: self.deposit,
            cargo: self.cargo,
            delivered: self.delivered,
            field: self.field.as_ref(),
            battle,
        }
        .serialize(serializer)
    }
}
