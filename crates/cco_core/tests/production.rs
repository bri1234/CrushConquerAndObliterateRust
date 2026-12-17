//! Catalog consistency across all factions.
use cco_core::{
    BuildingKind, Faction,
    Product::{self, *},
    ProductionKind, Upgrade,
};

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
