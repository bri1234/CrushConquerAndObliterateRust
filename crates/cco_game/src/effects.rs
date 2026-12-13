//! Short presentation cues derived exclusively from authoritative events.
use crate::{Match, Phase, field::position};
use bevy::prelude::*;
use cco_core::{Event, Fog, Product, Tile};
use std::time::Duration;

/// An impact trace or expanding ring with a remaining lifetime in seconds.
pub struct Flash(Tile, Tile, f32);

/// Play one short synthesized placeholder tone per event batch.
#[allow(clippy::too_many_arguments)]
pub fn show(
    mut revision: Local<u64>,
    mut game: ResMut<Match>,
    controls: Res<crate::controls::Controls>,
    mut commands: Commands,
    mut tones: ResMut<Assets<Pitch>>,
    time: Res<Time>,
    mut flashes: Local<Vec<Flash>>,
    mut gizmos: Gizmos,
) {
    if *revision != game.revision {
        flashes.clear();
        *revision = game.revision;
    }
    let me = game.player();
    let faction = game
        .replay
        .world()
        .skirmish()
        .map_or_else(Default::default, |b| b.sides[me as usize].faction);
    let mut tone = None;
    for event in std::mem::take(&mut game.events) {
        match event {
            Event::Boarded(p, _, carrier) if p == me => {
                let used = game
                    .replay
                    .world()
                    .flight(me, carrier)
                    .map_or(0, |f| f.used());
                game.feedback = format!("Boarded {used}/{} places", cco_core::GLIDER_CAPACITY);
                tone = Some(520.);
            }
            Event::Unloaded(p, _, _, _) if p == me => {
                game.feedback = "Passenger deployed".into();
                tone = Some(680.);
            }
            Event::Ordered(p, item) if p == me => {
                game.feedback = format!("{} queued", faction.product(item).name);
                tone = Some(480.);
            }
            Event::Cancelled(p, item) if p == me => {
                game.feedback = format!(
                    "Refund +{}",
                    game.replay.world().skirmish().unwrap().sides[me as usize].price(item)
                );
                tone = Some(320.);
            }
            Event::Ready(p, item, t) if p == me => {
                game.feedback = format!("{} ready", faction.product(item).name);
                tone = Some(740.);
                flashes.push(Flash(t, t, 0.3));
            }
            Event::Delivered(p, n) if p == me => {
                tone = Some(560.);
                game.feedback = format!("Delivery +{n}");
            }
            Event::Impact(a, b)
                if game.replay.world().fog(me, a) == Fog::Visible
                    && game.replay.world().fog(me, b) == Fog::Visible =>
            {
                flashes.push(Flash(a, b, 0.16));
                tone = Some(126.);
            }
            Event::Blast(t) if game.replay.world().fog(me, t) == Fog::Visible => {
                flashes.push(Flash(t, t, 0.3));
                tone = Some(83.);
            }
            Event::Rejected { player, .. } if player == me => {
                game.feedback = "Order rejected".into()
            }
            Event::Finished(_) => tone = Some(660.),
            _ => {}
        }
    }
    if let Some(hz) = tone
        && !game.muted
    {
        commands.spawn((
            AudioPlayer(tones.add(Pitch::new(hz, Duration::from_millis(70)))),
            PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.08)),
        ));
    }
    if game.phase == Phase::Setup {
        flashes.clear();
        return;
    }
    let world = game.replay.world();
    if let Some(b) = world.skirmish() {
        // Repeatable sites use their tile as identity. Never draw enemy
        // construction plans or bars for contacts outside current sight.
        for (p, side) in b.sides.iter().enumerate() {
            let mut active = side.queue.front().map(|j| j.product);
            for site in side.buildings().filter(|s| s.product().defense()) {
                let t = site.site().at;
                if let Some(hp) = site.health() {
                    if world.fog(me, t) != Fog::Visible {
                        continue;
                    }
                    let ratio =
                        f32::from(hp) / f32::from(side.faction.product(site.product()).health);
                    if ratio < 1. {
                        let top = position(t) + Vec3::Y * 1.25;
                        let half = Vec3::new(0.3, 0., -0.3);
                        gizmos.line(top - half, top + half, Color::BLACK);
                        gizmos.line(
                            top - half,
                            top - half + half * 2. * ratio,
                            Color::srgb(1. - ratio, ratio, 0.16),
                        );
                    }
                } else if p == me as usize {
                    let color = if active == Some(site.product()) {
                        active = None;
                        Color::srgb(1., 0.77, 0.2)
                    } else {
                        Color::srgb(0.14, 0.9, 1.)
                    };
                    gizmos.cube(
                        Transform::from_translation(position(t) + Vec3::Y * 0.05)
                            .with_scale(Vec3::new(0.95, 0.03, 0.95)),
                        color,
                    );
                }
            }
        }
        for item in Product::BUILDINGS.into_iter().filter(|p| !p.defense()) {
            if !b.sides[me as usize].built(item)
                && (!controls.manual
                    || b.sides[me as usize].queue.iter().any(|j| j.product == item))
            {
                let Some((t, size)) = b.foundation(me, item) else {
                    continue;
                };
                let edge = f32::from(size);
                let half = (edge - 1.) * 0.5;
                let center = position(t) + Vec3::new(half, 0.05, half);
                let active = b.sides[me as usize]
                    .queue
                    .front()
                    .is_some_and(|j| j.product == item);
                gizmos.cube(
                    Transform::from_translation(center).with_scale(Vec3::new(
                        edge - 0.05,
                        0.03,
                        edge - 0.05,
                    )),
                    if active {
                        Color::srgb(1., 0.77, 0.2)
                    } else {
                        Color::srgb(0.14, 0.9, 1.)
                    },
                );
            }
        }
        for u in world.contacts(me) {
            let ratio = world.health(u.id).unwrap_or_default() as f32
                / f32::from(
                    b.sides[u.owner as usize]
                        .faction
                        .product(u.kind.into())
                        .health,
                );
            if ratio < 1. {
                let start = position(u.at) + Vec3::Y * 1.1;
                let half = Vec3::new(0.27, 0., -0.27);
                gizmos.line(start - half, start + half, Color::BLACK);
                gizmos.line(
                    start - half,
                    start - half + half * 2. * ratio,
                    Color::srgb(1. - ratio, ratio, 0.16),
                );
            }
        }
    }
    flashes.retain_mut(|Flash(a, b, left)| {
        if world.fog(me, *a) != Fog::Visible || world.fog(me, *b) != Fog::Visible {
            return false;
        }
        let color = Color::srgb(1., 0.6, 0.12);
        if a == b {
            gizmos.circle(
                Isometry3d::new(
                    position(*a) + Vec3::Y * 0.2,
                    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                ),
                (0.31 - *left) * 4.,
                color,
            );
        } else {
            gizmos.line(
                position(*a) + Vec3::Y * 0.6,
                position(*b) + Vec3::Y * 0.6,
                color,
            );
        }
        if game.phase != Phase::Paused {
            *left -= time.delta_secs();
        }
        *left > 0.
    });
}
