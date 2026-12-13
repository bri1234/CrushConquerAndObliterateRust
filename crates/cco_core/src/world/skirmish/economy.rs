//! Oil transport, delivery cadence and tanker position.
use super::{Event, Product, Side, Skirmish, Tile};

impl Side {
    /// Two ticks per lane step in either direction and twelve ticks at the endpoints.
    fn lane_steps(&self) -> u32 {
        self.custom_sites()
            .find(|s| Product::from(s.kind) == Product::Converter)
            .map_or(2, |s| s.lane.len() as u32 - 1)
    }

    /// Dock at the oil field, load a finite batch, return and credit exactly once.
    pub(super) fn transfer(&mut self, p: u8, events: &mut Vec<Event>) {
        if !self.built(Product::Converter) || (self.stock == 0 && self.cargo == 0) {
            return;
        }
        let steps = self.lane_steps();
        self.phase = (self.phase + 1) % (4 * steps + 12);
        if self.phase == 2 * steps + 8 {
            self.cargo = self.stock.min(self.faction.rules().shipment);
            self.stock -= self.cargo;
            events.push(Event::Loaded(p));
        } else if self.phase == 0 {
            self.delivered += self.cargo;
            self.credits.0 += self.cargo;
            events.push(Event::Delivered(p, self.cargo));
            self.cargo = 0;
        }
    }
}
impl Skirmish {
    /// Tanker travels in an exclusive service lane and dwells at each end.
    pub fn tanker(&self, p: u8) -> Option<Tile> {
        let side = self.sides.get(p as usize)?;
        if !side.built(Product::Converter) {
            return None;
        }
        let steps = side.lane_steps();
        let index = (side.phase.min(4 * steps + 11 - side.phase) / 2).min(steps);
        if let Some(site) = side
            .custom_sites()
            .find(|s| Product::from(s.kind) == Product::Converter)
        {
            return site.lane.get(index as usize).copied();
        }
        Some(self.layout.lane(p, 4 - index as u8))
    }
}
