//! Research is paid once, ordered in the common queue and scoped to one seat.
use cco_core::ProductionBlockReason::*;
use cco_core::{Action::*, Event, Product::*, Replay, Upgrade::*};

const DEMO: &[u8] = include_bytes!("../../../fixtures/research.json");

fn at(tick: u32) -> Replay {
    let mut r = Replay::parse(DEMO).unwrap();
    for _ in 0..tick {
        r.step().unwrap();
    }
    r
}

#[test]
fn restored_research_changes_future_batches_only() {
    let mut r = at(67);
    let blue = &r.world().skirmish().unwrap().sides[0];
    assert_eq!(blue.cargo, 40);
    assert_eq!(blue.shipment(), 40);
    assert_eq!(
        blue.blocked(Research(Automation)),
        Some(MissingPrerequisite(Research(Refining)))
    );
    let mut restored = at(0);
    restored.restore(&r.snapshot()).unwrap();
    while let Some(events) = r.step() {
        assert_eq!(events, restored.step().unwrap());
        assert!(!events.iter().any(|e| matches!(e, Event::Rejected { .. })));
        let [blue, red] = &r.world().skirmish().unwrap().sides;
        let t = r.world().tick();
        assert_eq!(blue.shipment(), if t >= 76 { 50 } else { 40 });
        assert_eq!(blue.duration(Striker), if t >= 124 { 12 } else { 15 });
        assert_eq!(blue.depot_rate(), if t >= 183 { 4 } else { 2 });
        assert_eq!(red.shipment(), 40);
        assert_eq!(red.duration(Striker), 15);
        assert_eq!(red.depot_rate(), 2);
        if t == 95 {
            assert!(events.contains(&Event::Delivered(0, 50)));
        }
        assert_eq!(restored.state_hash(), r.state_hash());
    }
    assert_eq!(r.state_hash(), 0x5055_1f0a_7a74_8a6d);
}

#[test]
fn the_queue_holds_a_single_claim_and_cancel_refunds_it() {
    let mut r = at(57);
    let tech = Research(Refining);
    let side = &r.world().skirmish().unwrap().sides[0];
    let expected = side.credits() + side.price(tech);
    assert_eq!(side.blocked(tech), Some(ResearchQueued));
    r.issue(0, Purchase(tech));
    r.issue(0, Cancel);
    let events = r.step().unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::Rejected { .. })));
    assert!(events.contains(&Event::Cancelled(0, tech)));
    let side = &r.world().skirmish().unwrap().sides[0];
    assert_eq!(side.credits(), expected);
    assert!(!side.upgraded(Refining));
    assert!(side.blocked(tech).is_none());
    let done = at(76);
    assert_eq!(
        done.world().skirmish().unwrap().sides[0].blocked(tech),
        Some(AlreadyResearched)
    );
}
