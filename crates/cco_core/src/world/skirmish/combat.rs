//! Simultaneous hits, casualties and salvage.
use super::{BattleTick, Event, PlayerId, Product, Tile, Unit};

/// The closest enemy in range wins. Stable identity breaks distance ties.
fn closest(units: &[Unit], enemy: PlayerId, at: Tile, range: u16) -> Option<usize> {
    units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.owner == enemy)
        .map(|(i, u)| (at.distance(u.cell()), u.id, i))
        .filter(|(d, _, _)| *d <= range)
        .min()
        .map(|(_, _, i)| i)
}

impl BattleTick<'_> {
    /// Resolve nearby opponents first. Accumulate damage before removing casualties.
    pub(super) fn combat(&mut self, events: &mut Vec<Event>) {
        let battle = &mut *self.battle;
        let mut hits = vec![0u16; self.units.len()];
        let mut structure_hits = battle
            .sides
            .each_ref()
            .map(|s| vec![0u16; s.buildings.len()]);
        for actor in self.units.iter() {
            let at = actor.cell();
            let role = actor.kind.into();
            let amount = battle.sides[actor.owner as usize]
                .faction
                .product(role)
                .damage;
            if amount == 0 {
                continue;
            }
            let enemy = actor.owner.opponent();
            if let Some(i) = closest(self.units, enemy, at, 3) {
                hits[i] = hits[i].saturating_add(amount);
                events.push(Event::Impact(at, self.units[i].cell()));
            } else if let Some((_, i)) = battle.sides[enemy as usize]
                .buildings
                .iter()
                .enumerate()
                .filter(|(_, b)| b.health.is_some())
                .map(|(i, b)| (at.distance(b.site.at), i))
                .filter(|(d, _)| *d <= 3)
                .min()
            {
                let damage = &mut structure_hits[enemy as usize][i];
                *damage = damage.saturating_add(amount);
                events.push(Event::Impact(
                    at,
                    battle.sides[enemy as usize].buildings[i].site.at,
                ));
            } else if at.distance(battle.layout.home(enemy.into())) <= 4 {
                let hp = &mut battle.sides[enemy as usize].hq;
                *hp = hp.saturating_sub(amount);
                events.push(Event::Impact(at, battle.layout.home(enemy.into())));
            }
        }
        // Towers get their last pulse even when destroyed in this exchange.
        for owner in [PlayerId::Blue, PlayerId::Red] {
            let side = &battle.sides[owner as usize];
            for tower in side.buildings().filter(|b| b.health.is_some()) {
                let at = tower.site.at;
                if let Some(range) = tower.product().tower_range()
                    && let Some(i) = closest(self.units, owner.opponent(), at, u16::from(range))
                {
                    hits[i] = hits[i].saturating_add(side.faction.product(tower.product()).damage);
                    events.push(Event::Impact(at, self.units[i].cell()));
                }
            }
        }
        for (side, damage) in battle.sides.iter_mut().zip(structure_hits) {
            for (building, amount) in side.buildings.iter_mut().zip(damage) {
                if let Some(hp) = &mut building.health {
                    hp.damage(amount);
                    if hp.0 == 0 {
                        events.push(Event::Blast(building.site.at));
                    }
                }
            }
            side.buildings.retain(|b| b.health() != Some(0));
        }
        for (u, amount) in self.units.iter_mut().zip(hits) {
            u.health.damage(amount);
            if u.health.0 == 0 {
                let side = &mut battle.sides[u.owner as usize];
                side.credits.0 += side.faction.salvage(side.built(Product::Factory));
                events.push(Event::Blast(u.cell()));
                events.push(Event::Destroyed(u.id.0));
                if let Some(flight) = &u.flight {
                    events.extend(flight.passenger_ids().map(Event::Destroyed));
                }
            }
        }
        self.units.retain(|u| u.health.0 > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Building, BuildingId, BuildingState, Health, Site, World};
    use super::*;
    use crate::{BuildingKind, Scenario};

    fn defended() -> World {
        let mut world = World::initial(Scenario::Skirmish, 9);
        world.battle.as_mut().unwrap().sides[0]
            .buildings
            .push(Building {
                id: BuildingId(1),
                site: Site {
                    at: Tile(8, 10),
                    kind: BuildingKind::ArcTower,
                    lane: vec![],
                },
                state: BuildingState::Operational,
                health: Some(Health(2)),
                custom: true,
            });
        world.units[0].position = Tile(3, 14).into();
        world.units[1].position = Tile(10, 10).into();
        world
    }

    #[test]
    fn simultaneous_destruction_frees_the_tile() {
        let mut w = defended();
        w.units[1].health = Health(5);
        let at = Tile(8, 10);
        assert!(w.skirmish().unwrap().reserved().contains(&at));
        let mut events = vec![];
        w.battle_view().unwrap().combat(&mut events);
        assert!(events.contains(&Event::Blast(at)));
        assert!(events.contains(&Event::Destroyed(2)));
        assert!(!w.skirmish().unwrap().reserved().contains(&at));
        assert!(w.can_place(at, 1));
    }

    #[test]
    fn equal_distance_uses_stable_unit_identity() {
        let mut w = defended();
        w.units[0].owner = PlayerId::Red;
        w.units[0].position = Tile(8, 12).into();
        let mut events = vec![];
        w.battle_view().unwrap().combat(&mut events);
        assert!(events.contains(&Event::Impact(Tile(8, 10), Tile(8, 12))));
        assert_eq!(w.health(1), Some(5));
        assert_eq!(w.health(2), Some(10));
    }
}
