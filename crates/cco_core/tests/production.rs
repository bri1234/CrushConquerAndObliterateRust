//! Catalog consistency, deterministic identity and producer binding.
use cco_core::{
    Action::*,
    BuildingKind, BuildingState, Event, Faction, Map,
    Product::{self, *},
    ProductionKind, Replay, Side, Tile, Upgrade,
};

/// Access the blue queue at the current boundary.
fn blue(game: &Replay) -> &Side {
    &game.world().skirmish().unwrap().sides[0]
}

#[test]
fn catalog_roles_and_dependencies_agree_for_every_faction() {
    for faction in Faction::ALL {
        for item in Product::BUILDINGS {
            let spec = faction.product(item);
            let ProductionKind::Structure(kind) = spec.production else {
                panic!("{item:?}")
            };
            assert_eq!(Product::from(kind), item);
            assert!(spec.size > 0);
            assert_eq!(spec.producer(), None);
            assert_eq!(item.defense(), spec.health > 0);
        }
        for item in [
            Scout, Striker, Reaper, SysTech, Glider, Seeder, Bulwark, Radiator,
        ] {
            let spec = faction.product(item);
            let ProductionKind::Mobile { kind, producer } = spec.production else {
                panic!("{item:?}")
            };
            assert_eq!(Product::from(kind), item);
            assert_eq!(kind.places().is_none(), item == Glider);
            let expected = match item {
                Bulwark | Radiator => BuildingKind::MacroFactory,
                _ => BuildingKind::Factory,
            };
            assert_eq!(producer, expected);
            let mut required = spec.prerequisites();
            assert_eq!(required.next(), Some(producer.into()));
            assert!(!required.any(|req| req == producer.into()));
        }
        for tech in [Upgrade::Refining, Upgrade::Automation, Upgrade::Overhaul] {
            let spec = faction.product(Research(tech));
            assert_eq!(spec.production, ProductionKind::Research(tech));
            assert_eq!(spec.producer(), Some(BuildingKind::Lab));
            assert_eq!(spec.prerequisites().next(), Some(Lab));
        }
    }
}

#[test]
fn rejected_inputs_and_previews_do_not_consume_ids() {
    let mut game = Replay::multiplayer(Map::basin(), 9).unwrap();
    let mut reference = Replay::multiplayer(Map::basin(), 9).unwrap();
    game.world().plan_site(0, Converter, Tile(3, 6)).unwrap();
    game.issue(0, Purchase(Factory));
    for r in [&mut game, &mut reference] {
        // Enqueue in reverse order. Both seats share one canonical sequence.
        for seat in [1, 0] {
            r.issue(seat, Purchase(Converter));
        }
        r.step().unwrap();
        let [a, b] = &r.world().skirmish().unwrap().sides;
        assert!(a.queue[0].id < b.queue[0].id);
        assert_ne!(a.queue[0].building_id, b.queue[0].building_id);
        assert!(a.building_by_id(b.queue[0].building_id).is_none());
    }
    assert_eq!(blue(&game).queue, blue(&reference).queue);
}

#[test]
fn rebuilding_a_cancelled_wall_after_restore_never_reuses_ids() {
    let mut game = Replay::multiplayer(Map::basin(), 9).unwrap();
    game.issue(0, Purchase(Converter));
    for _ in 0..15 {
        game.step().unwrap();
    }
    let [a, b] = [Tile(8, 9), Tile(8, 10)];
    for at in [a, b] {
        game.issue(0, Place(Wall, at));
    }
    game.step().unwrap();
    let side = blue(&game);
    let first = side.queue[0].building_id;
    let removed = side.queue[1].building_id;
    let cancelled = side.queue[1].id;
    assert_ne!(first, removed);
    game.issue(0, Cancel);
    game.step().unwrap();
    assert!(blue(&game).building_by_id(removed).is_none());

    let mut copy = Replay::parse(&game.recording()).unwrap();
    copy.restore(&game.snapshot()).unwrap();
    assert_eq!(blue(&game).queue, blue(&copy).queue);
    for r in [&mut game, &mut copy] {
        r.issue(0, Place(Wall, b));
        r.step().unwrap();
        let job = &blue(r).queue[1];
        assert!(job.id > cancelled);
        let rebuilt = job.building_id;
        assert_ne!(rebuilt, removed);
        assert_eq!(blue(r).building_by_id(rebuilt).unwrap().site().at, b);
        assert!(r.step().unwrap().contains(&Event::Ready(0, Wall, a)));
        let side = blue(r);
        assert_eq!(
            side.building_by_id(first).unwrap().state(),
            BuildingState::Operational
        );
        assert_eq!(
            side.building_by_id(rebuilt).unwrap().state(),
            BuildingState::UnderConstruction
        );
    }
    assert_eq!(blue(&game).queue, blue(&copy).queue);
    assert_eq!(game.snapshot(), copy.snapshot());
}

#[test]
fn queued_units_and_research_keep_their_actual_producer() {
    let mut seen = std::collections::HashSet::new();
    for data in [
        include_bytes!("../../../fixtures/industry.json").as_slice(),
        include_bytes!("../../../fixtures/research.json").as_slice(),
    ] {
        let mut game = Replay::parse(data).unwrap();
        while game.step().is_some() {
            let side = blue(&game);
            for job in &side.queue {
                let Some(kind) = side.faction.product(job.product).producer() else {
                    continue;
                };
                let producer = side.building_by_id(job.building_id).unwrap();
                assert_eq!(producer.state(), BuildingState::Operational);
                assert_eq!(producer.site().kind, kind);
                seen.insert(producer.product());
            }
        }
    }
    assert_eq!(seen, [Lab, Factory, MacroFactory].into_iter().collect());
}

#[test]
fn product_rules_precede_capacity_and_capacity_precedes_price() {
    use cco_core::ProductionBlockReason::*;
    let mut game = Replay::multiplayer(Map::basin(), 9).unwrap();
    game.issue(0, Purchase(Converter));
    for _ in 0..15 {
        game.step().unwrap();
    }
    game.issue(0, Purchase(Factory));
    for _ in 15..75 {
        game.step().unwrap();
    }
    for _ in 0..6 {
        game.issue(0, Purchase(Scout));
    }
    game.step().unwrap();
    let side = blue(&game);
    assert_eq!(side.queue.len(), 6);
    assert_eq!(side.credits(), 0);
    assert_eq!(side.blocked(Factory), Some(SiteAlreadyOrdered));
    assert_eq!(side.blocked(Reaper), Some(MissingPrerequisite(Turbine)));
    assert_eq!(side.blocked(Striker), Some(QueueFull));
    game.issue(0, Cancel);
    game.step().unwrap();
    assert_eq!(blue(&game).blocked(Striker), Some(InsufficientCredits));
    assert_eq!(blue(&game).blocked(Scout), None);
}
