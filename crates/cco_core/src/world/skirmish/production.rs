//! Authoritative orders, production queue and scripted opponent.
use super::{
    Action, BattleTick, Building, BuildingId, BuildingState, Event, Health, Job, PlayerId, Product,
    ProductionKind, Site, Skirmish, Unit, World,
};

impl World {
    /// Apply an order using the same economy rules for both players.
    pub(in crate::world) fn action(
        &mut self,
        p: u8,
        order: Action,
        events: &mut Vec<Event>,
    ) -> bool {
        let plan = if let Action::Place(item, at) = order {
            let Ok(site) = self.plan_site(p, item, at) else {
                return false;
            };
            Some(site)
        } else {
            None
        };
        let Some(battle) = &mut self.battle else {
            return false;
        };
        let Some(side) = battle.sides.get_mut(p as usize) else {
            return false;
        };
        match order {
            Action::Purchase(item) | Action::Place(item, _) => {
                if !battle.purchase(p, item, plan) {
                    return false;
                }
                events.push(Event::Ordered(p, item));
            }
            Action::Cancel => {
                let Some(job) = side.queue.pop_back() else {
                    return false;
                };
                if matches!(
                    side.faction.product(job.product).production,
                    ProductionKind::Structure(_)
                ) {
                    let i = side
                        .buildings
                        .iter()
                        .position(|b| b.id == job.building_id)
                        .expect("queued construction reserves its site");
                    debug_assert_eq!(side.buildings[i].state, BuildingState::UnderConstruction);
                    side.buildings.remove(i);
                }
                side.credits.0 += side.price(job.product);
                events.push(Event::Cancelled(p, job.product));
            }
            Action::Board { unit, carrier } => return self.board(p, unit, carrier),
            Action::Unload { carrier } => return self.request_unload(p, carrier),
            Action::Assault => {
                for u in self
                    .units
                    .iter_mut()
                    .filter(|u| u8::from(u.owner) == p && u.flight.is_none())
                {
                    u.redirect(Some(battle.layout.home(1 - p)), false);
                }
            }
        }
        true
    }

    /// Computer commander builds the same economy, then sends regular waves.
    pub(super) fn script(&mut self, events: &mut Vec<Event>) {
        if self.tick.0 < 40 {
            return;
        }
        let Some(battle) = &self.battle else {
            return;
        };
        let side = &battle.sides[1];
        if side.queue.is_empty() && self.tick.0.is_multiple_of(10) {
            let item = side.next_site().unwrap_or(Product::Striker);
            if side.blocked(item).is_none() {
                self.action(1, Action::Purchase(item), events);
            }
        }
        if self.tick.0.is_multiple_of(140) {
            self.action(1, Action::Assault, events);
        }
    }
}

impl Skirmish {
    /// Bind one accepted order to a new foundation or an existing producer.
    /// Both seats share one sequence. Rejection and previews leave it untouched.
    fn purchase(&mut self, p: u8, item: Product, plan: Option<Site>) -> bool {
        let side = &mut self.sides[p as usize];
        if side.blocked(item).is_some() || (item.needs_site() && plan.is_none()) {
            return false;
        }

        let id = self.next_order;
        let spec = side.faction.product(item);
        let building_id = if let ProductionKind::Structure(kind) = spec.production {
            let custom = plan.is_some();
            let site = if let Some(site) = plan {
                site
            } else {
                let Some((at, _)) = self.layout.foundation(p, side.faction, item) else {
                    return false;
                };
                Site {
                    kind,
                    at,
                    lane: vec![],
                }
            };
            // A construction order creates exactly one building.
            let building_id = BuildingId(id.0);
            side.buildings.push(Building {
                id: building_id,
                site,
                state: BuildingState::UnderConstruction,
                health: None,
                custom,
            });
            building_id
        } else {
            let producer = spec
                .producer()
                .expect("units and research require a producer");
            side.operational(producer.into())
                .expect("availability requires an operational producer")
                .id()
        };

        self.next_order.0 += 1;
        side.credits.0 -= side.price(item);
        side.queue.push_back(Job {
            id,
            building_id,
            product: item,
            remaining: side.duration(item),
        });
        true
    }
}

impl BattleTick<'_> {
    /// Finish at most one prepaid order. Wait if every factory exit is occupied.
    pub(super) fn production(&mut self, owner: PlayerId, events: &mut Vec<Event>) {
        let p = u8::from(owner);
        let battle = &mut *self.battle;
        let side = &mut battle.sides[p as usize];
        side.transfer(p, events);
        let Some(job) = side.queue.front_mut() else {
            return;
        };
        job.remaining = job.remaining.saturating_sub(1);
        if job.remaining > 0 {
            return;
        }
        let item = job.product;
        let building_id = job.building_id;
        let spec = side.faction.product(item);
        let building = side
            .buildings
            .iter_mut()
            .find(|b| b.id == building_id)
            .expect("a queued job retains its foundation or producer");
        let origin = building.site.at;
        let at = match spec.production {
            ProductionKind::Structure(kind) => {
                debug_assert_eq!(building.site.kind, kind);
                debug_assert_eq!(building.state, BuildingState::UnderConstruction);
                building.state = BuildingState::Operational;
                if item.defense() {
                    building.health = Some(Health(spec.health));
                }
                origin
            }
            ProductionKind::Research(tech) => {
                side.upgrades.push(tech);
                origin
            }
            ProductionKind::Mobile { kind, .. } => {
                let reserved = battle.reserved();
                let Some(at) = battle.producer_exits(p, origin).into_iter().find(|t| {
                    !reserved.contains(t)
                        && self.field.map.passable(*t)
                        && !self.units.iter().any(|u| u.occupies(*t))
                }) else {
                    return;
                };
                let id = battle.next_id;
                battle.next_id.0 += 1;
                self.units.push(Unit {
                    id,
                    owner,
                    kind,
                    position: kind.spawn_position(at, self.field.subcells),
                    crossing: None,
                    goal: None,
                    retries: None,
                    pending: Default::default(),
                    flight: (kind == super::UnitKind::Glider).then(Box::default),
                    boarding: None,
                    health: Health(spec.health),
                });
                at
            }
        };
        battle.sides[p as usize].queue.pop_front();
        events.push(Event::Ready(p, item, at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scenario, Tile};

    /// Deliberately change storage order to distinguish identity from FIFO position.
    #[test]
    fn cancellation_and_completion_follow_the_reserved_site_after_reordering() {
        let mut world = World::initial(Scenario::Skirmish, 9);
        let mut events = Vec::new();
        assert!(world.action(0, Action::Purchase(Product::Converter), &mut events));
        for _ in 0..15 {
            world.advance(&[]);
        }
        let [a, b, c] = [Tile(8, 9), Tile(8, 10), Tile(8, 11)];
        for at in [a, b, c] {
            assert!(world.action(0, Action::Place(Product::Wall, at), &mut events));
        }
        world.advance(&[]);
        let side = &mut world.battle.as_mut().unwrap().sides[0];
        side.buildings[1..].reverse();
        assert!(world.action(0, Action::Cancel, &mut events));
        for _ in 0..3 {
            world.advance(&[]);
        }
        let side = &world.skirmish().unwrap().sides[0];
        assert_eq!(
            side.buildings()
                .filter(|b| b.product() == Product::Wall)
                .map(|building| (building.site().at, building.health()))
                .collect::<Vec<_>>(),
            [(b, None), (a, Some(32))]
        );
    }
}
