//! Repair surviving units after casualties have been removed.
use super::{BattleTick, BuildingState, Product, Tile, UnitKind};

impl BattleTick<'_> {
    /// Repair survivors once per second after simultaneous damage. A depot
    /// restores two or four points and a nearby technician one. Only the best applies.
    pub(super) fn service_units(&mut self) {
        let battle = &*self.battle;
        let depots = [0u8, 1].map(|p| {
            battle.sides[p as usize]
                .building(Product::Depot)
                .filter(|building| building.state() == BuildingState::Operational)
                .map(|building| building.site().at)
        });
        if depots == [None, None] && !self.units.iter().any(|u| u.kind == UnitKind::SysTech) {
            return;
        }
        let techs: Vec<_> = self
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::SysTech)
            .map(|u| (u.id, u.owner, u.cell()))
            .collect();
        for unit in self.units.iter_mut() {
            let at = unit.cell();
            let seat = unit.owner as usize;
            let rate = if depots[seat].is_some_and(|Tile(x, y)| {
                let nearest = Tile(at.0.clamp(x, x + 1), at.1.clamp(y, y + 1));
                at.distance(nearest) <= 3
            }) {
                battle.sides[seat].depot_rate()
            } else if techs
                .iter()
                .any(|&(id, p, t)| p == unit.owner && id != unit.id && t.distance(at) <= 2)
            {
                1
            } else {
                continue;
            };
            let max = battle.sides[seat].faction.product(unit.kind.into()).health;
            unit.health.repair(rate, max);
        }
    }
}
