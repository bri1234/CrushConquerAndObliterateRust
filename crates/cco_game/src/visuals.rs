//! Visual catalog keyed by simulation role. Team colors belong to seats, not models.
use cco_core::{Faction, Product};

/// Scale per foundation tile for structures, absolute scale for mobile actors.
#[derive(Clone, Copy)]
pub struct Visual {
    pub file: &'static str,
    pub scale: f32,
    pub clip: Option<usize>,
}

/// All factions provide six basic roles. The additional models are optional.
pub struct Roster {
    pub hq: Visual,
    pub tanker: Visual,
    converter: Visual,
    factory: Visual,
    scout: Visual,
    striker: Visual,
    advanced: Option<[Visual; 13]>,
}

impl Roster {
    /// Resolve an economy role independently of the visible product name.
    pub fn product(&self, product: Product) -> Option<Visual> {
        Some(match product {
            Product::Converter => self.converter,
            Product::Factory => self.factory,
            Product::Scout => self.scout,
            Product::Striker => self.striker,
            Product::Turbine => self.advanced?[0],
            Product::Depot => self.advanced?[1],
            Product::Reaper => self.advanced?[2],
            Product::SysTech => self.advanced?[3],
            Product::Glider => self.advanced?[4],
            Product::Research(_) => return None,
            Product::Lab => self.advanced?[5],
            Product::MacroFactory => self.advanced?[6],
            Product::Seeder => self.advanced?[7],
            Product::Bulwark => self.advanced?[8],
            Product::Radiator => self.advanced?[9],
            Product::Wall => self.advanced?[10],
            Product::ArcTower => self.advanced?[11],
            Product::SolarTower => self.advanced?[12],
        })
    }

    /// The loading and validation paths traverse identical content.
    pub fn all(&self) -> impl Iterator<Item = Visual> {
        [
            self.hq,
            self.tanker,
            self.converter,
            self.factory,
            self.scout,
            self.striker,
        ]
        .into_iter()
        .chain(self.advanced.into_iter().flatten())
    }
}

/// Scene zero is the gameplay model. Clips repeat on the exported player.
const fn model(file: &'static str, scale: f32, clip: Option<usize>) -> Visual {
    Visual { file, scale, clip }
}

const SERIES9: Roster = Roster {
    advanced: Some([
        model("series9/windturbine.glb", 0.30, Some(0)),
        model("series9/wartungsdepot.glb", 0.214, None),
        model("series9/schnitter.glb", 0.44, Some(0)),
        model("series9/systech.glb", 0.43, Some(0)),
        model("series9/transportgleiter.glb", 0.40, Some(0)),
        model("series9/schuppen.glb", 0.18, None),
        model("series9/makroboterfabrik.glb", 0.24, None),
        model("series9/saatstreuer.glb", 0.39, Some(0)),
        model("series9/robopanzer.glb", 0.38, Some(0)),
        model("series9/radiator.glb", 0.46, Some(0)),
        model("series9/grenzwall.glb", 0.77, None),
        model("series9/blitzgenerator.glb", 0.335, None),
        model("series9/solarverstaerker.glb", 0.59, None),
    ]),
    hq: model("series9/rechenzentrum.glb", 1. / 4.4, None),
    converter: model("series9/energiekonverter.glb", 0.245, None),
    factory: model("series9/mikroboterfabrik.glb", 0.245, None),
    scout: model("series9/spaehroboter.glb", 0.59, Some(0)),
    striker: model("series9/angriffsroboter.glb", 0.52, Some(0)),
    tanker: model("series9/tankeroid.glb", 0.48, Some(0)),
};

impl Visual {
    /// Keep the reference scale and animation while loading an independent export.
    const fn with_file(self, file: &'static str) -> Self {
        Self { file, ..self }
    }
}

/// Each placeholder can be replaced without affecting either other faction.
static SURVIVORS: Roster = Roster {
    advanced: Some([
        model("survivors/windturbine.glb", 0.30, Some(0)),
        model("survivors/wartungsdepot.glb", 0.214, None),
        model("survivors/schnitter.glb", 0.44, Some(0)),
        model("survivors/systech.glb", 0.43, Some(0)),
        model("survivors/transportgleiter.glb", 0.40, Some(0)),
        model("survivors/schuppen.glb", 0.18, None),
        model("survivors/makroboterfabrik.glb", 0.24, None),
        model("survivors/saatstreuer.glb", 0.39, Some(0)),
        model("survivors/robopanzer.glb", 0.38, Some(0)),
        model("survivors/radiator.glb", 0.46, Some(0)),
        model("survivors/grenzwall.glb", 0.77, None),
        model("survivors/blitzgenerator.glb", 0.335, None),
        model("survivors/solarverstaerker.glb", 0.59, None),
    ]),
    hq: SERIES9.hq.with_file("survivors/rechenzentrum.glb"),
    converter: SERIES9
        .converter
        .with_file("survivors/energiekonverter.glb"),
    factory: SERIES9.factory.with_file("survivors/mikroboterfabrik.glb"),
    scout: SERIES9.scout.with_file("survivors/spaehroboter.glb"),
    striker: SERIES9.striker.with_file("survivors/angriffsroboter.glb"),
    tanker: SERIES9.tanker.with_file("survivors/tankeroid.glb"),
};

/// Separate paths keep the Mutants independent of changes to the Survivors.
static MUTANTS: Roster = Roster {
    advanced: Some([
        model("mutants/windturbine.glb", 0.30, Some(0)),
        model("mutants/wartungsdepot.glb", 0.214, None),
        model("mutants/schnitter.glb", 0.44, Some(0)),
        model("mutants/systech.glb", 0.43, Some(0)),
        model("mutants/transportgleiter.glb", 0.40, Some(0)),
        model("mutants/schuppen.glb", 0.18, None),
        model("mutants/makroboterfabrik.glb", 0.24, None),
        model("mutants/saatstreuer.glb", 0.39, Some(0)),
        model("mutants/robopanzer.glb", 0.38, Some(0)),
        model("mutants/radiator.glb", 0.46, Some(0)),
        model("mutants/grenzwall.glb", 0.77, None),
        model("mutants/blitzgenerator.glb", 0.335, None),
        model("mutants/solarverstaerker.glb", 0.59, None),
    ]),
    hq: SERIES9.hq.with_file("mutants/rechenzentrum.glb"),
    converter: SERIES9.converter.with_file("mutants/energiekonverter.glb"),
    factory: SERIES9.factory.with_file("mutants/mikroboterfabrik.glb"),
    scout: SERIES9.scout.with_file("mutants/spaehroboter.glb"),
    striker: SERIES9.striker.with_file("mutants/angriffsroboter.glb"),
    tanker: SERIES9.tanker.with_file("mutants/tankeroid.glb"),
};

/// Stand-ins from the project's other Series 9 exports. No survivor or mutant art.
static RELAY: Roster = Roster {
    advanced: None,
    hq: model("series9/feuerleitzentrale.glb", 0.25, Some(0)),
    converter: model("series9/oelfoerderanlage.glb", 0.32, None),
    factory: model("series9/makroboterfabrik.glb", 0.24, None),
    scout: model("series9/radiator.glb", 0.46, Some(0)),
    striker: model("series9/robopanzer.glb", 0.38, Some(0)),
    tanker: model("series9/mobile_oelfoerderanlage.glb", 0.36, Some(0)),
};

/// Adding a faction extends this catalog without changing the renderer.
pub fn roster(faction: Faction) -> &'static Roster {
    match faction {
        Faction::Series9 => &SERIES9,
        Faction::Survivors => &SURVIVORS,
        Faction::Mutants => &MUTANTS,
        Faction::Relay => &RELAY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path};

    #[test]
    fn only_supported_roles_have_visuals() {
        for faction in Faction::ALL {
            for product in [
                Product::Turbine,
                Product::Depot,
                Product::Reaper,
                Product::SysTech,
                Product::Glider,
                Product::Lab,
                Product::MacroFactory,
                Product::Seeder,
                Product::Bulwark,
                Product::Radiator,
                Product::Wall,
                Product::ArcTower,
                Product::SolarTower,
            ] {
                assert_eq!(
                    roster(faction).product(product).is_some(),
                    faction != Faction::Relay
                );
            }
        }
    }

    #[test]
    fn replacement_models_have_independent_paths() {
        for (faction, prefix) in [
            (Faction::Survivors, "survivors/"),
            (Faction::Mutants, "mutants/"),
        ] {
            let paths: Vec<_> = roster(faction).all().map(|visual| visual.file).collect();
            assert!(paths.iter().all(|path| path.starts_with(prefix)));
            assert_eq!(paths.into_iter().collect::<BTreeSet<_>>().len(), 19);
        }
    }

    /// Inspect actual GLB scene, material references and selected animation tracks.
    #[test]
    fn catalog_has_complete_team_painted_models() {
        let mut files = BTreeSet::new();
        for spec in Faction::ALL.into_iter().flat_map(|f| roster(f).all()) {
            assert!(spec.scale.is_finite() && spec.scale > 0.);
            let bytes = fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets")
                    .join(spec.file),
            )
            .unwrap();
            assert_eq!(&bytes[..4], b"glTF");
            let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
            assert!(json["scenes"][0]["nodes"][0].is_number());
            let team = json["materials"]
                .as_array()
                .unwrap()
                .iter()
                .position(|m| m["name"] == "TeamColor")
                .unwrap();
            assert!(json["meshes"].as_array().unwrap().iter().any(|mesh| {
                mesh["primitives"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["material"] == team)
            }));
            if let Some(i) = spec.clip {
                assert!(json["animations"][i]["channels"][0].is_object());
            }
            files.insert(spec.file);
        }
        let manifest: BTreeSet<_> = include_str!("../assets.sha256")
            .lines()
            .map(|line| line.split_whitespace().nth(1).unwrap())
            .collect();
        assert_eq!(files, manifest);
    }
}
