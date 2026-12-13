//! Wire data and structural validation. Gameplay legality stays in cco_core.
use super::{Failure, PER_TICK};
use cco_core::{Action, Faction, MIRROR, Tile};
use serde::{Deserialize, Serialize};
/// Both sides compare all negotiated values before accepting readiness.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    pub(super) protocol: u16,
    #[serde(default, skip_serializing_if = "is_mirror")]
    pub(super) factions: [Faction; 2],
    pub(super) replay: u8,
    pub(super) snapshot: u8,
    pub(super) rules: u32,
    pub(super) map_sha256: String,
    pub(super) seed: u64,
    pub(super) tick_hz: u8,
    pub(super) initial: u64,
}

/// Preserve the original wire representation for Series 9 peers.
fn is_mirror(pair: &[Faction; 2]) -> bool {
    *pair == MIRROR
}

/// A command's sequence is its position in its owner's single tick packet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Intent {
    Action(Action),
    Move { unit: u32, to: Tile },
    March { unit: u32, to: Tile },
    Waypoint { unit: u32, to: Tile },
    Stop { unit: u32 },
}

/// Hash at the boundary before applying this batch. The final batch is empty.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    pub(super) tick: u32,
    pub(super) hash: u64,
    pub(super) terminal: bool,
    pub(super) orders: Vec<Intent>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Packet {
    Hello(Identity),
    Ready,
    Batch(Frame),
}

/// Reject unsupported versions and mismatched map or rules before readiness.
pub(super) fn compatible(a: &Identity, b: &Identity) -> Result<(), Failure> {
    if a.protocol != b.protocol {
        return Err(Failure::Incompatible("protocol"));
    }
    if a.factions != b.factions {
        return Err(Failure::Incompatible("factions"));
    }
    if a.replay != b.replay || a.snapshot != b.snapshot {
        return Err(Failure::Incompatible("recording format"));
    }
    if a.rules != b.rules || a.tick_hz != b.tick_hz {
        return Err(Failure::Incompatible("ruleset"));
    }
    if a.map_sha256 != b.map_sha256 {
        return Err(Failure::Incompatible("map"));
    }
    if a.seed != b.seed || a.initial != b.initial {
        return Err(Failure::Incompatible("initial state"));
    }
    Ok(())
}

/// Validate structural bounds. Ownership and economics are checked by the simulation.
pub(super) fn valid(orders: &[Intent], [width, height]: [u8; 2]) -> bool {
    orders.len() <= PER_TICK
        && orders.iter().all(|i| match i {
            Intent::Action(Action::Place(_, t)) => t.0 < width && t.1 < height,
            Intent::Action(Action::Board { unit, carrier }) => {
                *unit != 0 && *carrier != 0 && unit != carrier
            }
            Intent::Action(Action::Unload { carrier }) => *carrier != 0,
            Intent::Action(_) => true,
            Intent::Stop { unit } => *unit != 0,
            Intent::Move { unit, to }
            | Intent::March { unit, to }
            | Intent::Waypoint { unit, to } => *unit != 0 && to.0 < width && to.1 < height,
        })
}
