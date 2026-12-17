//! Synchronize visible simulation actors with painted, animated GLB scenes.
use crate::{
    Match, Phase, field,
    visuals::{Visual, roster},
};
use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};
use cco_core::{BuildingState, Faction, Fog, Tile};
use std::collections::HashMap;
/// A stable visual identity independent of Bevy entity allocation.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Actor {
    Mobile(u32),
    Base(Tile),
    Site(u8, cco_core::BuildingId),
    Tanker(u8),
}

/// Team material and optional loop attached when the GLB hierarchy arrives.
#[derive(Component)]
pub(crate) struct Model {
    file: &'static str,
    paint: Handle<StandardMaterial>,
    animation: Option<(Handle<AnimationGraph>, AnimationNodeIndex)>,
}

/// Model templates shared by all visual instances.
#[derive(Resource)]
pub(crate) struct Fleet {
    paints: [Handle<StandardMaterial>; 2],
    loops: HashMap<(&'static str, usize), (Handle<AnimationGraph>, AnimationNodeIndex)>,
}

impl Fleet {
    /// Team paint and animation handles are shared across instances.
    pub(crate) fn model(&self, visual: Visual, team: usize) -> Model {
        Model {
            file: visual.file,
            paint: self.paints[team].clone(),
            animation: visual.clip.map(|i| self.loops[&(visual.file, i)].clone()),
        }
    }
}

/// Cache animation graphs and team colors once at startup.
pub(crate) fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let paints = [Color::srgb(0.01, 0.65, 1.), Color::srgb(1., 0.12, 0.025)]
        .map(|color| materials.add(color));
    let mut loops = HashMap::new();
    for spec in Faction::ALL.into_iter().flat_map(|f| roster(f).all()) {
        if let Some(i) = spec.clip {
            loops.entry((spec.file, i)).or_insert_with(|| {
                let (graph, index) = AnimationGraph::from_clip(
                    server.load(GltfAssetLabel::Animation(i).from_asset(spec.file)),
                );
                (graphs.add(graph), index)
            });
        }
    }
    commands.insert_resource(Fleet { paints, loops });
}

/// Create visible roots as contacts appear. Remove stale models and their shadows.
pub(crate) fn sync(
    mut commands: Commands,
    game: Res<Match>,
    clock: Res<Time<Fixed>>,
    fleet: Res<Fleet>,
    server: Res<AssetServer>,
    mut models: Query<(Entity, &Actor, &Model, &mut Transform)>,
    mut unseen: Local<HashMap<Actor, Entity>>,
) {
    let world = game.replay.world();
    let battle = world.skirmish();
    let team = |p: u8| roster(battle.map_or(Faction::Series9, |b| b.sides[p as usize].faction));
    let Some(map) = world.map() else {
        return;
    };
    // Index the visible roots once. Every successful lookup removes a key,
    // leaving only stale models to despawn after processing contacts.
    unseen.clear();
    unseen.extend(models.iter().map(|(e, a, _, _)| (*a, e)));
    let mut draw =
        |actor: Actor, owner: u8, visual: Visual, position: Vec3, scale: f32, direction: Vec3| {
            if let Some(entity) = unseen.remove(&actor)
                && let Ok((_, _, model, mut t)) = models.get_mut(entity)
            {
                if model.file != visual.file {
                    // Menu changes can preserve actor IDs while replacing the roster.
                    commands.entity(entity).despawn();
                } else {
                    t.translation = position;
                    if direction != Vec3::ZERO {
                        t.look_to(direction, Vec3::Y);
                    }
                    return;
                }
            }
            let mut transform =
                Transform::from_translation(position).with_scale(Vec3::splat(scale * visual.scale));
            if direction != Vec3::ZERO {
                transform.look_to(direction, Vec3::Y);
            }
            commands
                .spawn((
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(visual.file))),
                    transform,
                    fleet.model(visual, owner as usize),
                    actor,
                ))
                .observe(configure);
        };
    // Interpolate altitude together with the position. Keep the nose level
    // when the aircraft descends without changing its horizontal position.
    let position = |u: &cco_core::Contact| {
        field::position(u.at)
            + Vec3::new(f32::from(u.offset[0]), 0., f32::from(u.offset[1])) / 8.
            + Vec3::Y * if u.airborne { 1.6 } else { 0. }
    };
    for unit in world.contacts(game.player()) {
        let to = position(&unit);
        let from = game
            .previous
            .binary_search_by_key(&unit.id, |u| u.id)
            .ok()
            .map(|i| &game.previous[i])
            .map_or(to, position);
        let role = unit.kind.into();
        let alpha = if game.phase == Phase::Running && !game.replay.finished() {
            clock.overstep_fraction()
        } else {
            1.
        };
        let Some(visual) = team(unit.owner).product(role) else {
            error!("Missing visual for mobile role {role:?}");
            continue;
        };
        draw(
            Actor::Mobile(unit.id),
            unit.owner,
            visual,
            from.lerp(to, alpha),
            1.,
            (to - from) * Vec3::new(1., 0., 1.),
        );
    }
    for base in map.bases() {
        let half = base.size / 2;
        let t = Tile(base.at.0 + half, base.at.1 + half);
        if world.fog(game.player(), t) == Fog::Visible
            && battle.is_none_or(|b| b.sides[base.owner as usize].hq > 0)
        {
            let center =
                field::position(base.at) + Vec3::new(1., 0., 1.) * ((base.size as f32 - 1.) * 0.5);
            draw(
                Actor::Base(t),
                base.owner,
                team(base.owner).hq,
                center,
                base.size as f32,
                Vec3::ZERO,
            );
        }
    }
    if let Some(b) = battle {
        for p in 0..=1 {
            let side = &b.sides[p as usize];
            for building in side
                .buildings()
                .filter(|b| b.state() == BuildingState::Operational)
            {
                let item = building.product();
                let size = side.faction.product(item).size;
                let t = building.site().at;
                let offset = (size as f32 - 1.) * 0.5;
                if world.fog(game.player(), t) == Fog::Visible {
                    let Some(visual) = team(p).product(item) else {
                        error!("Missing visual for structure {item:?}");
                        continue;
                    };
                    draw(
                        Actor::Site(p, building.id()),
                        p,
                        visual,
                        field::position(t) + Vec3::new(offset, 0., offset),
                        size as f32,
                        Vec3::ZERO,
                    );
                }
            }
            if let Some(t) = b.tanker(p)
                && world.fog(game.player(), t) == Fog::Visible
            {
                draw(
                    Actor::Tanker(p),
                    p,
                    team(p).tanker,
                    field::position(t),
                    1.,
                    if (p == 0) == (side.cargo == 0) {
                        Vec3::NEG_X
                    } else {
                        Vec3::X
                    },
                );
            }
        }
    }
    for (_, entity) in unseen.drain() {
        commands.entity(entity).despawn();
    }
}

/// Apply shared paint only to tagged primitives and loop each exported action.
pub(crate) fn configure(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    models: Query<&Model>,
    mut players: Query<&mut AnimationPlayer>,
    mut surfaces: Query<(&GltfMaterialName, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let Ok(model) = models.get(ready.entity) else {
        return;
    };
    let mut painted = 0;
    let mut playing = false;
    for entity in children.iter_descendants(ready.entity) {
        if let Ok((name, mut material)) = surfaces.get_mut(entity)
            && name.0 == "TeamColor"
        {
            material.0 = model.paint.clone();
            painted += 1;
        }
        if let Some((graph, index)) = &model.animation
            && let Ok(mut player) = players.get_mut(entity)
        {
            player.play(*index).repeat();
            commands
                .entity(entity)
                .insert(AnimationGraphHandle(graph.clone()));
            playing = true;
        }
    }
    debug!("Model ready: {painted} painted surfaces, animation active: {playing}");
}
