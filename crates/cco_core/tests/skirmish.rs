//! Basin economy, production and terminal replay invariants.
use cco_core::{Action::*, Event, Outcome, Product::*, Replay, Tile};

const MATCH: &[u8] = include_bytes!("../../../fixtures/basin.json");

/// Reset the authored winning recording to a fresh human session.
fn start() -> Replay {
    Replay::parse(MATCH).unwrap().into_live()
}

#[test]
fn prerequisites_refund_and_finite_deliveries() {
    let mut game = start();
    game.command(Purchase(Factory));
    game.command(Purchase(Striker));
    game.command(Purchase(Converter));
    game.command(Purchase(Converter));
    let events = game.step().unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Rejected { .. }))
            .count(),
        3
    );
    assert_eq!(game.world().skirmish().unwrap().sides[0].credits(), 160);
    game.command(Cancel);
    game.step().unwrap();
    assert_eq!(game.world().skirmish().unwrap().sides[0].credits(), 240);
    game.command(Purchase(Converter));
    for _ in 0..15 {
        game.step().unwrap();
    }
    let side = &game.world().skirmish().unwrap().sides[0];
    assert!(side.built(cco_core::Product::Converter));
    assert_eq!(game.world().skirmish().unwrap().tanker(0), Some(Tile(4, 8)));
    for _ in 0..12 {
        game.step().unwrap();
    }
    let side = &game.world().skirmish().unwrap().sides[0];
    assert_eq!(game.world().skirmish().unwrap().tanker(0), Some(Tile(2, 8)));
    assert_eq!((side.stock, side.cargo, side.credits()), (2360, 40, 160));
    for _ in 0..8 {
        game.step().unwrap();
    }
    let side = &game.world().skirmish().unwrap().sides[0];
    assert_eq!(
        (side.stock, side.cargo, side.delivered, side.credits()),
        (2360, 0, 40, 200)
    );
    assert!(!game.world().can_place(Tile(2, 8), 1));
}

#[test]
fn fifo_cancels_tail_and_deploys_first_order() {
    let mut game = start();
    game.command(Purchase(Converter));
    for _ in 0..15 {
        game.step().unwrap();
    }
    game.command(Purchase(Factory));
    for _ in 0..20 {
        game.step().unwrap();
    }
    game.command(Purchase(Striker));
    game.command(Purchase(Scout));
    game.command(Purchase(Scout));
    game.command(Cancel);
    let events = game.step().unwrap();
    assert!(events.contains(&Event::Cancelled(0, Scout)));
    assert!(events.iter().any(|e| matches!(e, Event::Rejected { .. })));
    let side = &game.world().skirmish().unwrap().sides[0];
    assert_eq!((side.queue.len(), side.credits()), (1, 40));
    for _ in 0..14 {
        game.step().unwrap();
    }
    assert!(game.world().unit_kind(3) == Some(cco_core::UnitKind::Striker));
    assert_eq!(game.world().health(3), Some(24));
}

#[test]
fn victory_restores_and_replays_with_exact_totals() {
    let mut game = Replay::parse(MATCH).unwrap();
    for _ in 0..119 {
        game.step().unwrap();
    }
    let mut restored = Replay::parse(MATCH).unwrap();
    restored.restore(&game.snapshot()).unwrap();
    while let Some(events) = game.step() {
        assert_eq!(restored.step().unwrap(), events);
        assert_eq!(restored.state_hash(), game.state_hash());
    }
    let battle = game.world().skirmish().unwrap();
    assert_eq!(battle.result, Some(Outcome::Winner(0)));
    assert_eq!(game.world().tick(), 210);
    assert_eq!(
        battle
            .sides
            .each_ref()
            .map(|s| (s.credits(), s.delivered, s.hq)),
        [(60, 360, 35), (40, 280, 0)]
    );
    let mut playback = Replay::parse(&game.completed_recording().unwrap()).unwrap();
    while playback.step().is_some() {}
    assert_eq!(playback.state_hash(), game.state_hash());
    assert_eq!(playback.world().tick(), 210);
    assert!(restored.step().is_none());
}

#[test]
fn unattended_player_loses_to_script() {
    let mut game = start();
    while game.step().is_some() {}
    assert_eq!(
        game.world().skirmish().unwrap().result,
        Some(Outcome::Winner(1))
    );
    assert!(game.world().tick() < 1800);
}
