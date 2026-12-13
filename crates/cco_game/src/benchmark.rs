//! Repeatable renderer workloads, deliberately independent of the active simulation grid.
use crate::{
    field,
    models::{Fleet, configure, setup},
    view,
};
use bevy::{
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{
            DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin, resolve_encoder,
        },
        renderer::{PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems},
    },
    window::{PresentMode, WindowResolution},
    world_serialization::WorldInstanceReady,
};
use std::time::Instant;

/// Fixed synthetic scenes. Static disables clips but preserves the moving formations.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
enum Scene {
    Base,
    Group,
    Battle,
    Static,
}

impl Scene {
    /// Actors, columns, spacing in tiles and orthographic scale.
    fn layout(self) -> (usize, usize, f32, f32) {
        match self {
            Self::Base => (10, 5, 2.7, 1.0),
            Self::Group => (96, 12, 1.05, 1.25),
            Self::Battle | Self::Static => (1000, 40, 0.65, 2.0),
        }
    }
}

/// All times except timestamps are milliseconds. Ignore pipeline warmup.
#[derive(Resource)]
struct Samples {
    start: Instant,
    loaded: Option<f64>,
    warmup: usize,
    frame: Vec<f64>,
    gpu: Vec<f64>,
    last_gpu: Option<Instant>,
}

/// Mark the time at which every GLB has instantiated its hierarchy.
#[derive(Component)]
struct Loaded;

/// Position relative to the center of the formation.
#[derive(Component)]
struct March(Vec3);

/// Start the regular renderer with a fixed, uncapped 1080p camera.
pub fn run(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let scene = match name {
        "base" => Scene::Base,
        "group" => Scene::Group,
        "battle" => Scene::Battle,
        "static" => Scene::Static,
        _ => return Err("expected --benchmark base|group|battle|static".into()),
    };
    let start = Instant::now();
    let mut app = App::new();
    app.insert_resource(scene)
        .insert_resource(Samples {
            start,
            loaded: None,
            warmup: 0,
            frame: vec![],
            gpu: vec![],
            last_gpu: None,
        })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_plugins(
            DefaultPlugins
                .set(crate::assets::plugin()?)
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: format!("CCO benchmark | {scene:?}"),
                        resolution: WindowResolution::new(1920, 1080)
                            .with_scale_factor_override(1.),
                        resizable: false,
                        decorations: false,
                        present_mode: PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(RenderDiagnosticsPlugin)
        .add_systems(Startup, ((setup, view::setup), populate).chain())
        .add_systems(Update, (march, sample));
    app.sub_app_mut(RenderApp).add_systems(
        RenderGraph,
        (
            timestamp::<true>.in_set(RenderGraphSystems::Begin),
            timestamp::<false>
                .after(RenderGraphSystems::Render)
                .before(resolve_encoder),
        ),
    );
    if !app.run().is_success() {
        return Err("benchmark did not complete".into());
    }
    Ok(())
}

/// The two exclusive systems run on the schedule's calling thread. Bracket the
/// entire graph on the GPU queue without summing nested or overlapping passes.
fn timestamp<const START: bool>(world: &mut World) {
    let mut encoder = world
        .resource::<RenderDevice>()
        .create_command_encoder(&default());
    let recorder = world.resource::<DiagnosticsRecorder>();
    if START {
        recorder.begin_time_span(&mut encoder, "cco_frame".into());
    } else {
        recorder.end_time_span(&mut encoder);
    }
    world
        .resource_mut::<PendingCommandBuffers>()
        .push_encoder(encoder, "cco_timestamp");
}

/// Place the grid along the camera's right and forward axes so every center fits.
fn origin(i: usize, count: usize, columns: usize, spacing: f32) -> Vec3 {
    let x = (i % columns) as f32 - (columns - 1) as f32 * 0.5;
    let z = (i / columns) as f32 - (count / columns - 1) as f32 * 0.5;
    Vec3::new(x + z, 0., z - x) * (spacing * std::f32::consts::FRAC_1_SQRT_2)
}

/// Use production assets, materials, animation graphs, lighting and terrain.
fn populate(
    mut commands: Commands,
    scene: Res<Scene>,
    fleet: Res<Fleet>,
    server: Res<AssetServer>,
    mut camera: Single<&mut Projection, With<Camera3d>>,
    ground: Res<field::Ground>,
    mut images: ResMut<Assets<Image>>,
) {
    let (count, columns, spacing, scale) = scene.layout();
    if let Projection::Orthographic(p) = &mut **camera {
        p.scale = scale;
    }
    let game = cco_core::Replay::parse(include_bytes!("../../../fixtures/basin.json")).unwrap();
    crate::terrain::Painter::default().paint(
        game.world(),
        &mut images.get_mut(&ground.0).unwrap(),
        0,
        &[],
    );
    for i in 0..count {
        let start = origin(i, count, columns, spacing);
        let team = usize::from(i >= count / 2);
        let kind = if *scene == Scene::Base {
            i % 5
        } else {
            3 + i % 2
        };
        let roster = crate::visuals::roster(cco_core::Faction::Series9);
        use cco_core::Product;
        let (mut visual, size) = match kind {
            0 => (roster.hq, 0.6),
            1 => (
                roster
                    .product(Product::Converter)
                    .expect("Series 9 basic role"),
                0.5,
            ),
            2 => (
                roster
                    .product(Product::Factory)
                    .expect("Series 9 basic role"),
                0.5,
            ),
            3 => (
                roster.product(Product::Scout).expect("Series 9 basic role"),
                0.59,
            ),
            _ if *scene == Scene::Base => (roster.tanker, 0.48),
            _ => (
                roster
                    .product(Product::Striker)
                    .expect("Series 9 basic role"),
                0.52,
            ),
        };
        if *scene == Scene::Static {
            visual.clip = None;
        }
        let mut root = commands.spawn((
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(visual.file))),
            Transform::from_translation(start).with_scale(Vec3::splat(size)),
            fleet.model(visual, team),
        ));
        if *scene != Scene::Base {
            root.insert(March(start));
        }
        root.observe(configure)
            .observe(|event: On<WorldInstanceReady>, mut commands: Commands| {
                commands.entity(event.entity).insert(Loaded);
            });
    }
}

/// Move opposing rows smoothly without changing the amount of visible geometry.
fn march(time: Res<Time<Real>>, mut units: Query<(&March, &mut Transform)>) {
    let offset = (time.elapsed_secs() * 1.5).sin() * 0.32;
    for (start, mut t) in &mut units {
        t.translation = start.0 + Vec3::new(offset, 0., -offset) * (start.0.x + start.0.z).signum();
    }
}

/// Record only fresh device measurements. A missing timestamp remains missing.
#[allow(clippy::too_many_arguments)]
fn sample(
    mut data: ResMut<Samples>,
    scene: Res<Scene>,
    loaded: Query<(), With<Loaded>>,
    clips: Query<&AnimationPlayer>,
    time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    window: Single<&Window>,
    mut exit: MessageWriter<AppExit>,
) {
    if data.start.elapsed().as_secs() > 120 {
        error!("Timed out while measuring {scene:?}");
        exit.write(AppExit::error());
        return;
    }
    if loaded.iter().len() != scene.layout().0 {
        return;
    }
    if data.loaded.is_none() {
        data.loaded = Some(data.start.elapsed().as_secs_f64() * 1000.);
    }
    if data.warmup < 60 {
        data.warmup += 1;
        return;
    }
    data.frame.push(time.delta_secs_f64() * 1000.);
    if let Some(sample) = diagnostics
        .get(&DiagnosticPath::const_new("render/cco_frame/elapsed_gpu"))
        .and_then(|d| d.measurement())
        && data.last_gpu != Some(sample.time)
    {
        data.last_gpu = Some(sample.time);
        data.gpu.push(sample.value);
    }
    if data.frame.len() == 180 {
        let animations = clips
            .iter()
            .filter(|player| player.playing_animations().next().is_some())
            .count();
        let fps = 1000. * data.frame.len() as f64 / data.frame.iter().sum::<f64>();
        println!(
            "BENCH scene={:?} resolution={}x{} models={} animated={animations} scale={} load_ms={:.2} fps={fps:.2}",
            *scene,
            window.physical_width(),
            window.physical_height(),
            loaded.iter().len(),
            scene.layout().3,
            data.loaded.unwrap()
        );
        stats("frame_ms", &mut data.frame);
        stats("gpu_ms", &mut data.gpu);
        exit.write(AppExit::Success);
    }
}

/// Nearest-rank percentiles. Values are wall frame intervals or GPU durations.
fn stats(label: &str, data: &mut [f64]) {
    if data.is_empty() {
        println!("BENCH {label} unavailable");
        return;
    }
    data.sort_unstable_by(f64::total_cmp);
    let at = |p: usize| data[(p * data.len()).div_ceil(100) - 1];
    println!(
        "BENCH {label} n={} p50={:.3} p95={:.3} p99={:.3}",
        data.len(),
        at(50),
        at(95),
        at(99)
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formation_fits_the_orthographic_view() {
        for scene in [Scene::Base, Scene::Group, Scene::Battle, Scene::Static] {
            let (n, c, d, scale) = scene.layout();
            for i in 0..n {
                let p = origin(i, n, c, d);
                assert!(
                    (p.x - p.z).abs() * std::f32::consts::FRAC_1_SQRT_2 + 1.
                        < scale * 5. * 16. / 9.
                );
                assert!(
                    (p.x + p.z).abs() * 0.5 * std::f32::consts::FRAC_1_SQRT_2 + 1. < scale * 5.
                );
            }
        }
    }
}
