//! Read-only recording transport. The virtual clock controls playback speed.
//! A seek uses normal simulation steps without emitting intermediate events.
use crate::{Match, Phase, controls::Controls};
use bevy::prelude::*;
use std::time::{Duration, Instant};

const RATES: [f32; 5] = [0.25, 0.5, 1., 2., 4.];
const JUMP: i32 = 10 * cco_network::TICK_HZ as i32;
const ACCENT: Color = Color::srgb(0.28, 0.9, 0.98);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Toggle,
    Shift(i32),
    Jump(u32),
    Faster,
    Slower,
    Cycle,
}

/// Open a mapped recording from setup only after parsing it successfully.
/// Preserve setup choices but never run the selected bot during playback.
pub(crate) fn open(
    game: &mut Match,
    controls: &mut Controls,
    path: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let replay = cco_core::Replay::parse(&std::fs::read(path)?)?;
    if replay.world().map().is_none() {
        return Err("expected a mapped recording".into());
    }
    game.replay = replay;
    game.playback = true;
    game.phase = Phase::Running;
    reset(game, controls);
    *controls = Controls::new(game.replay.world(), 0);
    Ok(())
}

/// The target may take several frames to reach on a long recording.
#[derive(Default)]
pub(crate) struct Review {
    visible: bool,
    target: Option<u32>,
    terminal: Option<u32>,
}

impl Review {
    /// A partial recording ends at its declared boundary. For a full battle,
    /// remember the first observed victory even after the viewer rewinds.
    fn end(&self, game: &Match) -> u32 {
        self.terminal.unwrap_or_else(|| game.replay.duration())
    }

    fn handle(
        &mut self,
        action: Action,
        game: &mut Match,
        clock: &mut Time<Virtual>,
        controls: &mut Controls,
    ) {
        let now = game.replay.world().tick();
        let end = self.end(game);
        match action {
            Action::Faster | Action::Slower | Action::Cycle => {
                let current = RATES
                    .iter()
                    .position(|&r| r == clock.relative_speed())
                    .unwrap_or(2);
                let next = match action {
                    Action::Faster => (current + 1).min(RATES.len() - 1),
                    Action::Slower => current.saturating_sub(1),
                    _ => (current + 1) % RATES.len(),
                };
                clock.set_relative_speed(RATES[next]);
            }
            Action::Toggle if game.phase == Phase::Running && !game.replay.finished() => {
                clock.pause();
                game.phase = Phase::Paused;
            }
            Action::Toggle => {
                self.target = None;
                if game.replay.finished() {
                    game.replay.rewind();
                    reset(game, controls);
                }
                game.phase = Phase::Running;
                clock.unpause();
            }
            Action::Shift(_) | Action::Jump(_) => {
                let dest = match action {
                    Action::Shift(amount) => {
                        self.target.unwrap_or(now).saturating_add_signed(amount)
                    }
                    Action::Jump(t) => t,
                    _ => unreachable!(),
                }
                .min(end);
                if dest < now {
                    game.replay.rewind();
                }
                reset(game, controls);
                self.target = Some(dest);
                clock.pause();
                game.phase = Phase::Paused;
            }
        }
    }

    /// Time limits only decide when to yield to the renderer. The target
    /// and all visited positions depend solely on the recording.
    fn advance(&mut self, game: &mut Match, clock: &mut Time<Virtual>) {
        if let Some(target) = self.target {
            let start = Instant::now();
            while game.replay.world().tick() < target && !game.replay.finished() {
                game.replay.step();
                if start.elapsed() >= Duration::from_millis(6) {
                    break;
                }
            }
            if game.replay.world().tick() >= target {
                self.target = None;
            }
        }
        if game.replay.finished() {
            self.terminal = Some(game.replay.world().tick());
            self.target = None;
            clock.pause();
            game.phase = if game
                .replay
                .world()
                .skirmish()
                .is_some_and(|b| b.result.is_some())
            {
                Phase::Results
            } else {
                Phase::Paused
            };
        }
    }
}

/// Keep the camera and local mute setting. A selection from another point
/// in the recording may refer to a unit that has not been produced yet.
fn reset(game: &mut Match, controls: &mut Controls) {
    game.previous.clear();
    game.events.clear();
    game.feedback.clear();
    game.revision += 1;
    let center = controls.center;
    *controls = Controls::default();
    controls.center = center;
}

/// Bottom strip between the radar and the command panel. Use a second
/// row above the radar on windows too narrow for all three overlays.
pub(crate) fn bounds(window: &Window) -> Rect {
    let narrow = window.width() < 860.;
    let width = if narrow {
        (window.width() - 24.).clamp(1., 520.)
    } else {
        (window.width() - 440.).min(592.)
    };
    let center = vec2(
        window.width() * 0.5,
        window.height() - if narrow { 226. } else { 56. },
    );
    Rect::from_center_size(center, vec2(width, 74.))
}

#[derive(Component, Clone, Copy)]
pub(crate) enum Part {
    Frame,
    Rail,
    Progress,
    Handle,
    Button(usize),
    Counter,
}

const BUTTONS: [(Action, &str); 6] = [
    (Action::Shift(-JUMP), "-10s"),
    (Action::Shift(-1), "<"),
    (Action::Toggle, "Play"),
    (Action::Shift(1), ">"),
    (Action::Shift(JUMP), "+10s"),
    (Action::Cycle, "1x"),
];

/// Paint and hit-test in the same logical coordinates, including high DPI.
impl Part {
    fn rect(self, outer: Rect, fraction: f32) -> Rect {
        let left = outer.min.x + 12.;
        let top = outer.min.y + 14.;
        let span = (outer.width() - 24.).max(1.);
        let at = left + span * fraction;
        let unit = span / 10.;
        match self {
            Self::Frame => outer,
            Self::Rail => Rect::new(left, top - 2., left + span, top + 2.),
            Self::Progress => Rect::new(left, top - 2., at, top + 2.),
            Self::Handle => Rect::new(at - 3., top - 6., at + 3., top + 6.),
            Self::Button(i) => {
                let x = left + unit * i as f32;
                Rect::new(x, top + 13., x + (unit - 4.).max(1.), top + 47.)
            }
            Self::Counter => Rect::new(left + unit * 6., top + 13., left + span, top + 47.),
        }
    }
}

pub(crate) fn setup(mut commands: Commands) {
    use Part::*;
    for part in [Frame, Rail, Progress, Handle, Counter]
        .into_iter()
        .chain((0..BUTTONS.len()).map(Button))
    {
        let mut entity = commands.spawn((
            part,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                padding: UiRect::top(px(if matches!(part, Button(_) | Counter) {
                    8.
                } else {
                    0.
                })),
                ..default()
            },
            BackgroundColor(Color::NONE),
            GlobalZIndex(match part {
                Frame => 5,
                Rail => 6,
                Progress => 7,
                _ => 8,
            }),
        ));
        if matches!(part, Button(_) | Counter) {
            entity.insert((
                Text::new(""),
                TextLayout::justify(Justify::Center),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        }
    }
}

fn keyboard(keys: &ButtonInput<KeyCode>, end: u32) -> Option<Action> {
    use KeyCode::*;
    let n = if keys.pressed(ShiftLeft) || keys.pressed(ShiftRight) {
        JUMP
    } else {
        1
    };
    [
        (Space, Action::Toggle),
        (ArrowLeft, Action::Shift(-n)),
        (ArrowRight, Action::Shift(n)),
        (Home, Action::Jump(0)),
        (End, Action::Jump(end)),
        (ArrowUp, Action::Faster),
        (ArrowDown, Action::Slower),
    ]
    .into_iter()
    .find_map(|(k, a)| keys.just_pressed(k).then_some(a))
}

/// Include a wider hit area than the painted rail for precise navigation.
fn clicked(outer: Rect, p: Vec2, end: u32) -> Option<Action> {
    let bar = Part::Rail.rect(outer, 0.);
    if bar.inflate(8.).contains(p) {
        let ratio = ((p.x - bar.min.x) / bar.width()).clamp(0., 1.);
        return Some(Action::Jump((ratio * end as f32).round() as u32));
    }
    BUTTONS.iter().enumerate().find_map(|(i, &(action, _))| {
        Part::Button(i)
            .rect(outer, 0.)
            .contains(p)
            .then_some(action)
    })
}

/// Resolve gestures before command rows and map selection, then present
/// the exact completed boundary, including paused and terminal frames.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive(
    mut game: ResMut<Match>,
    mut controls: ResMut<Controls>,
    mut clock: ResMut<Time<Virtual>>,
    window: Single<&Window>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut review: Local<Review>,
    mut parts: Query<(&Part, &mut Node, &mut BackgroundColor, Option<&mut Text>)>,
) {
    if !game.playback {
        if review.visible {
            for (_, mut node, _, _) in &mut parts {
                node.display = Display::None;
            }
            *review = Review::default();
        }
        return;
    }
    review.visible = true;
    let outer = bounds(&window);
    let cursor = window.cursor_position();
    let end = review.end(&game);
    let mut action = keyboard(&keys, end);
    if mouse.just_pressed(MouseButton::Left)
        && let Some(p) = cursor.filter(|&p| outer.contains(p))
    {
        mouse.clear_just_pressed(MouseButton::Left);
        action = clicked(outer, p, end);
    }
    if let Some(action) = action {
        review.handle(action, &mut game, &mut clock, &mut controls);
    }
    review.advance(&mut game, &mut clock);
    let tick = game.replay.world().tick();
    let end = review.end(&game);
    for (part, mut node, mut bg, text) in &mut parts {
        let rect = part.rect(outer, tick as f32 / end as f32);
        node.display = Display::Flex;
        node.left = px(rect.min.x);
        node.top = px(rect.min.y);
        node.width = px(rect.width());
        node.height = px(rect.height());
        bg.0 = match *part {
            Part::Frame => Color::srgba(0.022, 0.051, 0.074, 0.97),
            Part::Rail => Color::srgb(0.16, 0.29, 0.34),
            Part::Progress => ACCENT,
            Part::Handle => Color::WHITE,
            Part::Button(_) if cursor.is_some_and(|p| rect.contains(p)) => {
                Color::srgb(0.06, 0.4, 0.5)
            }
            Part::Button(2) => Color::srgb(0.03, 0.32, 0.38),
            Part::Button(_) => Color::srgb(0.065, 0.16, 0.21),
            Part::Counter => Color::NONE,
        };
        let Some(mut text) = text else { continue };
        let label = match *part {
            Part::Button(2) if game.replay.finished() => "Replay".into(),
            Part::Button(2) if game.phase == Phase::Running => "Pause".into(),
            Part::Button(5) => format!("{}x", clock.relative_speed()),
            Part::Button(i) => BUTTONS[i].1.to_string(),
            _ => match review.target {
                Some(to) => format!("Seeking {tick} / {to}"),
                None => format!("Tick {tick} / {end}"),
            },
        };
        if text.0 != label {
            text.0 = label;
        }
    }
}

#[cfg(test)]
mod tests;
