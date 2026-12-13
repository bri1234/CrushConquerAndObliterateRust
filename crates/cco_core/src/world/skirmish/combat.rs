//! Simultaneous hits, casualties and salvage.
use super::{BattleTick, Event, Product};

impl BattleTick<'_> {
    /// Resolve nearby opponents first. Accumulate damage before removing casualties.
    pub(super) fn combat(&mut self, events: &mut Vec<Event>) {
        let battle = &mut *self.battle;
        let mut hits = vec![0u16; self.units.len()];
        for actor in self.units.iter() {
            let at = actor.position.tile();
            let role = actor.kind.into();
            let amount = battle.sides[actor.owner as usize]
                .faction
                .product(role)
                .damage;
            if amount == 0 {
                continue;
            }
            let enemy = actor.owner.opponent();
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
            } else if at.distance(battle.layout.home(enemy.into())) <= 4 {
                let hp = &mut battle.sides[enemy as usize].hq;
                *hp = hp.saturating_sub(amount);
                events.push(Event::Impact(at, battle.layout.home(enemy.into())));
            }
        }
        for (u, amount) in self.units.iter_mut().zip(hits) {
            u.health.damage(amount);
            if u.health.0 == 0 {
                let side = &mut battle.sides[u.owner as usize];
                side.credits.0 += side.faction.salvage(side.built(Product::Factory));
                events.push(Event::Blast(u.position.tile()));
                events.push(Event::Destroyed(u.id.0));
                if let Some(flight) = &u.flight {
                    events.extend(flight.passenger_ids().map(Event::Destroyed));
                }
            }
        }
        self.units.retain(|u| u.health.0 > 0);
    }
}
