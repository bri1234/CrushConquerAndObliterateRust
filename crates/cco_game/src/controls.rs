//! Input conversion and local-only overlays.
use crate::{Match, field, models::Actor};
use bevy::prelude::*;
use cco_core::{Formation, Tile};

/// Screen-aligned drag rectangle.
#[derive(Component)]
pub struct Marquee;

/// State excluded from the simulation hash.
#[derive(Resource, Default)]
pub struct Controls {
    pub center: Vec3,
    pub selected: Vec<u32>,
    drag: Option<Vec2>,
    pub formation: Formation,
    pub manual: bool,
    pub page: usize,
    pub placing: Option<cco_core::Product>,
}

impl Controls {
    /// Start a skirmish overlooking the friendly headquarters.
    pub fn new(world: &cco_core::World, player: u8) -> Self {
        let focus = world
            .map()
            .and_then(|m| m.spawns().iter().find(|s| s.owner == player))
            .map_or(Vec3::ZERO, |s| field::position(s.at));
        let center = world.skirmish().map_or(focus, |battle| {
            let home = field::position(battle.layout.home(player));
            let offset = Vec3::new(2.5, 0., 0.5);
            if player == 0 {
                home + offset
            } else {
                home - offset
            }
        });
        Self {
            center,
            ..default()
        }
    }
}

/// Map a logical cursor position inside the minimap back to a world tile.
fn minimap(cursor: Vec2, height: f32, dim: [u8; 2]) -> Option<Tile> {
    let p = cursor - Vec2::new(field::PAD, height - field::PAD - field::RADAR);
    if p.min_element() < 0. || p.max_element() >= field::RADAR {
        return None;
    }
    field::Overview::new(dim).pick(p / field::RADAR)
}

/// Collect click or marquee hits among visible, locally owned units only.
fn hits(points: &[(u32, Vec2)], start: Vec2, end: Vec2) -> Vec<u32> {
    if start.distance(end) < 5. {
        return points
            .iter()
            .filter(|(_, p)| p.distance(end) < 24.)
            .min_by(|(_, a), (_, b)| a.distance_squared(end).total_cmp(&b.distance_squared(end)))
            .map(|(id, _)| vec![*id])
            .unwrap_or_default();
    }
    let rect = Rect::from_corners(start, end);
    points
        .iter()
        .filter(|(_, p)| rect.contains(*p))
        .map(|(id, _)| *id)
        .collect()
}

/// Formation keys are independent of pointer focus and UI hit testing.
pub fn formation_shortcut(
    mut state: ResMut<Controls>,
    mut game: ResMut<Match>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if game.phase != crate::Phase::Running || game.playback {
        return;
    }
    if keys.just_pressed(KeyCode::KeyH) && !state.selected.is_empty() {
        let me = game.player();
        if let Some(link) = &mut game.network {
            let orders: Vec<_> = state
                .selected
                .iter()
                .map(|&unit| cco_network::Intent::Stop { unit })
                .collect();
            if !link.session.queue(&orders) {
                game.feedback = "Order batch full".into();
                return;
            }
        } else {
            game.replay.stop(me, &state.selected);
        }
        game.feedback = "Halt ordered".into();
    }
    if keys.just_pressed(KeyCode::KeyF) {
        state.formation = match state.formation {
            Formation::Compact => Formation::Line,
            Formation::Line => Formation::Column,
            Formation::Column => Formation::Compact,
        };
        game.feedback = format!("{:?} formation", state.formation);
    }
}

/// Apply selection gestures or queue movement for the next fixed tick.
#[allow(clippy::too_many_arguments)]
pub fn input(
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    window: Single<&Window>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut state: ResMut<Controls>,
    mut game: ResMut<Match>,
    models: Query<(&Actor, &Transform)>,
    mut positions: Local<std::collections::HashMap<u32, Vec3>>,
    mut points: Local<Vec<(u32, Vec2)>>,
    mut marquee: Single<&mut Node, With<Marquee>>,
    mut gizmos: Gizmos,
) {
    state
        .selected
        .retain(|id| game.replay.world().health(*id).is_some());
    let (cam, transform) = *camera;
    positions.clear();
    positions.extend(models.iter().filter_map(|(actor, transform)| match actor {
        Actor::Mobile(id) => Some((*id, transform.translation)),
        _ => None,
    }));
    points.clear();
    let me = game.player();
    for unit in game.replay.world().contacts(me).filter(|u| u.owner == me) {
        let Some(&position) = positions.get(&unit.id) else {
            continue;
        };
        if let Ok(screen) = cam.world_to_viewport(transform, position + Vec3::Y * 0.35) {
            points.push((unit.id, screen));
        }
        if state.selected.contains(&unit.id) {
            gizmos.circle(
                Isometry3d::new(
                    position + Vec3::Y * 0.04,
                    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                ),
                0.54,
                Color::srgb(0.35, 1., 0.33),
            );
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.selected.clear();
        state.placing = None;
        state.drag = None;
    }
    if !game.playback
        && keys.just_pressed(KeyCode::F9)
        && let Some(data) = game.replay.completed_recording()
    {
        let path = game.network.as_ref().map_or_else(
            || "target/last-match.json".to_string(),
            |n| format!("target/last-{:?}.json", n.session.report().role),
        );
        match std::fs::create_dir_all("target").and_then(|_| std::fs::write(&path, data)) {
            Ok(()) => {
                game.feedback = "Replay saved".into();
                info!("Saved {path}");
            }
            Err(err) => {
                game.feedback = "Replay save failed".into();
                error!("Could not save replay: {err}");
            }
        }
    }
    marquee.display = Display::None;
    if game.phase == crate::Phase::Running {
        show_routes(&game, &state.selected, &mut gizmos);
    }
    let Some(cursor) = window.cursor_position() else {
        state.drag = None;
        return;
    };
    if (game.phase != crate::Phase::Running
        && !(game.playback && game.phase == crate::Phase::Paused))
        || (game.playback && crate::review::bounds(&window).contains(cursor))
        || (game.replay.world().skirmish().is_some()
            && crate::command::over_panel(cursor, window.width()))
    {
        state.drag = None;
        return;
    }
    let dim = game.replay.world().map().unwrap().dimensions();
    let radar = minimap(cursor, window.height(), dim);
    let ground = cam
        .viewport_to_world(transform, cursor)
        .ok()
        .and_then(|r| r.plane_intersection_point(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y)))
        .and_then(|p| field::tile(p, dim));
    if let Some(t) = ground.filter(|_| radar.is_none() && state.placing.is_none())
        && let Some(b) = game.replay.world().skirmish()
        && let Some(site) = b.sides[me as usize]
            .buildings()
            .find(|s| s.site().at == t && s.health().is_some())
        && let Some(range) = site.product().tower_range()
    {
        coverage(&mut gizmos, t, range, dim, Color::srgb(0.35, 0.83, 1.));
    }
    if let Some(item) = state.placing {
        state.drag = None;
        if buttons.just_pressed(MouseButton::Right) {
            state.placing = None;
            game.feedback = "Placement cancelled".into();
        } else if radar.is_none()
            && let Some(at) = ground
        {
            placement(
                &mut game,
                item,
                at,
                buttons.just_pressed(MouseButton::Left),
                &mut state,
                &mut gizmos,
            );
        }
        return;
    }
    let mut order = buttons.just_pressed(MouseButton::Right);
    if buttons.just_pressed(MouseButton::Left) {
        if let Some(t) = radar {
            state.center = field::position(t);
        } else {
            state.drag = Some(cursor);
        }
    }
    if let Some(start) = state.drag {
        let rect = Rect::from_corners(start, cursor);
        if buttons.just_released(MouseButton::Left) {
            state.drag = None;
            let ids = hits(&points, start, cursor);
            let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            if ids.is_empty()
                && start.distance(cursor) < 5.
                && !state.selected.is_empty()
                && radar.is_none()
            {
                order = true;
            } else {
                if !shift {
                    state.selected.clear();
                }
                for id in ids {
                    if !state.selected.contains(&id) {
                        state.selected.push(id);
                    } else if shift && start.distance(cursor) < 5. {
                        state.selected.retain(|n| *n != id);
                    }
                }
            }
        } else if start.distance(cursor) >= 5. {
            marquee.display = Display::Flex;
            marquee.left = px(rect.min.x);
            marquee.top = px(rect.min.y);
            marquee.width = px(rect.width());
            marquee.height = px(rect.height());
        }
    }
    if buttons.just_pressed(MouseButton::Right)
        && radar.is_none()
        && !game.playback
        && let Some(&carrier) = hits(&points, cursor, cursor).first()
        && game.replay.world().flight(me, carrier).is_some()
        && board_selection(&mut game, &state.selected, carrier)
    {
        return;
    }
    if order
        && !game.playback
        && !state.selected.is_empty()
        && let Some(t) = radar.or(ground)
    {
        let append = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        order_move(&mut game, &state, t, append);
    }
}

/// Right clicking a friendly glider orders only selected ground actors to board.
pub(super) fn board_selection(game: &mut Match, selected: &[u32], carrier: u32) -> bool {
    let me = game.player();
    let w = game.replay.world();
    if w.flight(me, carrier).is_none() {
        return false;
    }
    let orders: Vec<_> = selected
        .iter()
        .filter(|&&id| w.unit_kind(id).is_some_and(|k| k.places().is_some()))
        .map(|&unit| cco_core::Action::Board { unit, carrier })
        .collect();
    if orders.is_empty() {
        return false;
    }
    if let Some(link) = &mut game.network {
        let batch: Vec<_> = orders
            .into_iter()
            .map(cco_network::Intent::Action)
            .collect();
        if !link.session.queue(&batch) {
            game.feedback = "Order batch full".into();
            return true;
        }
    } else {
        for order in orders {
            game.replay.command(order);
        }
    }
    game.feedback = "Approaching glider".into();
    true
}

/// Resolve the group once. Every peer receives the same concrete destinations.
pub(super) fn order_move(game: &mut Match, state: &Controls, t: Tile, append: bool) {
    let me = game.player();
    let slots = game
        .replay
        .world()
        .formation(me, &state.selected, t, state.formation);
    if slots.is_empty() {
        return;
    }
    if let Some(link) = &mut game.network {
        let orders: Vec<_> = slots
            .iter()
            .map(|&(unit, to)| {
                if append {
                    cco_network::Intent::Waypoint { unit, to }
                } else {
                    cco_network::Intent::March { unit, to }
                }
            })
            .collect();
        if !link.session.queue(&orders) {
            game.feedback = "Order batch full".into();
            return;
        }
    } else if append {
        game.replay.waypoint(me, &slots);
    } else {
        game.replay.march(me, &slots);
    }
    let label = if append { "Waypoint" } else { "Moving to" };
    game.feedback = format!("{label} {}, {}", t.0, t.1);
}

/// Draw the confirmed path as straight segments between stops. Highlight
/// the first leg in yellow and later destinations in cyan.
fn show_routes(game: &Match, selected: &[u32], gizmos: &mut Gizmos) {
    let world = game.replay.world();
    for &id in selected {
        let Some((x, y)) = world.tile(id) else {
            continue;
        };
        let mut start = field::position(Tile(x, y)) + Vec3::Y * 0.04;
        for (i, t) in world.waypoints(game.player(), id).enumerate() {
            let end = field::position(t) + Vec3::Y * 0.04;
            let color = if i == 0 {
                Color::srgb(1., 0.9, 0.28)
            } else {
                Color::srgb(0.25, 0.85, 1.)
            };
            gizmos.line(start, end, color);
            gizmos.circle(
                Isometry3d::new(end, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                0.32,
                color,
            );
            start = end;
        }
    }
}

/// Preview the same plan the simulation will recheck on its next confirmed tick.
fn placement(
    game: &mut Match,
    item: cco_core::Product,
    at: Tile,
    confirm: bool,
    state: &mut Controls,
    gizmos: &mut Gizmos,
) {
    let me = game.player();
    let w = game.replay.world();
    let Some(battle) = w.skirmish() else {
        state.placing = None;
        return;
    };
    let side = &battle.sides[me as usize];
    let edge = f32::from(side.faction.product(item).size);
    let center = field::position(at) + Vec3::new(1., 0., 1.) * ((edge - 1.) * 0.5);
    let plan = w.plan_site(me, item, at);
    let tint = if plan.is_ok() {
        Color::srgb(0.24, 1., 0.4)
    } else {
        Color::srgb(1., 0.15, 0.12)
    };
    gizmos.cube(
        Transform::from_translation(center + Vec3::Y * 0.12)
            .with_scale(Vec3::new(edge, 0.24, edge)),
        tint,
    );
    if let Some(radius) = item.tower_range() {
        coverage(gizmos, at, radius, w.map().unwrap().dimensions(), tint);
    }
    let site = match plan {
        Err(reason) => {
            game.feedback = crate::command::placement_message(reason);
            return;
        }
        Ok(site) => site,
    };
    for tile in site.lane {
        gizmos.cube(
            Transform::from_translation(field::position(tile) + Vec3::Y * 0.05)
                .with_scale(Vec3::new(0.6, 0.07, 0.6)),
            tint,
        );
    }
    game.feedback = "Click site / Esc cancels".into();
    if confirm {
        let order = cco_core::Action::Place(item, at);
        if let Some(link) = &mut game.network {
            if !link.session.queue(&[cco_network::Intent::Action(order)]) {
                game.feedback = "Order batch full".into();
                return;
            }
        } else {
            game.replay.command(order);
        }
        state.placing = None;
        game.feedback = "Site requested".into();
    }
}

/// Outline the exact tile boundaries of the cardinal range. Clip the
/// outline to the same map limits as the simulation.
fn coverage(gizmos: &mut Gizmos, center: Tile, radius: u8, [width, height]: [u8; 2], color: Color) {
    let r = i16::from(radius);
    let inside = |x: i16, y: i16| {
        (0..i16::from(width)).contains(&x)
            && (0..i16::from(height)).contains(&y)
            && (x - i16::from(center.0)).abs() + (y - i16::from(center.1)).abs() <= r
    };
    for y in i16::from(center.1) - r..=i16::from(center.1) + r {
        for x in i16::from(center.0) - r..=i16::from(center.0) + r {
            if !inside(x, y) {
                continue;
            }
            let point = field::position(Tile(x as u8, y as u8)) + Vec3::Y * 0.06;
            for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                if !inside(x + dx, y + dy) {
                    let edge = point + Vec3::new(dx as f32, 0., dy as f32) * 0.5;
                    let tangent = Vec3::new(dy as f32, 0., -dx as f32) * 0.5;
                    gizmos.line(edge - tangent, edge + tangent, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_box_and_radar_boundaries() {
        let points = [(1, Vec2::splat(21.)), (2, Vec2::splat(40.))];
        assert_eq!(hits(&points, Vec2::splat(39.), Vec2::splat(39.)), vec![2]);
        assert_eq!(hits(&points, Vec2::splat(50.), Vec2::ZERO), vec![1, 2]);
        assert_eq!(
            minimap(Vec2::new(18., 534.), 720., [24; 2]),
            Some(Tile(0, 0))
        );
        assert_eq!(minimap(Vec2::new(186., 534.), 720., [24; 2]), None);
    }
}
