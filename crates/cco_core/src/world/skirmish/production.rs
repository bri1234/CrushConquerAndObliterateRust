//! Authoritative orders, production queue and scripted opponent.
use super::{
    Action, BattleTick, Building, BuildingState, Event, Health, Job, PlayerId, Product,
    ProductionKind, Site, Unit, World,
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
                if side.blocked(item).is_some() || (item.needs_site() && plan.is_none()) {
                    return false;
                }
                if let ProductionKind::Structure(kind) = side.faction.product(item).production {
                    let custom = plan.is_some();
                    let site = match plan {
                        Some(site) => site,
                        None => {
                            let Some((at, _)) = battle.layout.foundation(p, side.faction, item)
                            else {
                                return false;
                            };
                            Site {
                                kind,
                                at,
                                lane: vec![],
                            }
                        }
                    };
                    side.buildings.push(Building {
                        site,
                        state: BuildingState::UnderConstruction,
                        health: None,
                        custom,
                    });
                }
                side.credits.0 -= side.price(item);
                side.queue.push_back(Job {
                    product: item,
                    remaining: side.duration(item),
                });
                events.push(Event::Ordered(p, item));
            }
            Action::Cancel => {
                let Some(job) = side.queue.pop_back() else {
                    return false;
                };
                // Cancel the newest matching foundation. Older instances can
                // already be operational or waiting ahead of this order.
                if let Some(i) = side.buildings.iter().rposition(|b| {
                    b.product() == job.product && b.state == BuildingState::UnderConstruction
                }) {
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
        let at = match side.faction.product(item).production {
            ProductionKind::Structure(kind) => {
                let building = side
                    .buildings
                    .iter_mut()
                    .find(|b| b.site.kind == kind && b.state == BuildingState::UnderConstruction)
                    .expect("queued construction reserves its site");
                building.state = BuildingState::Operational;
                if item.defense() {
                    building.health = Some(Health(side.faction.product(item).health));
                }
                building.site.at
            }
            ProductionKind::Research(tech) => {
                side.upgrades.push(tech);
                side.building(side.faction.product(item).producer().unwrap().into())
                    .expect("research requires a lab")
                    .site
                    .at
            }
            ProductionKind::Mobile { kind, .. } => {
                let reserved = battle.reserved();
                let Some(at) = battle.production_exits(p, item).into_iter().find(|t| {
                    !reserved.contains(t)
                        && self.field.map.passable(*t)
                        && !self.units.iter().any(|u| u.occupies(*t))
                }) else {
                    return;
                };
                let id = battle.next_id;
                battle.next_id.0 += 1;
                let health = battle.sides[p as usize].faction.product(item).health;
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
                    health: Health(health),
                });
                at
            }
        };
        battle.sides[p as usize].queue.pop_front();
        events.push(Event::Ready(p, item, at));
    }
}
