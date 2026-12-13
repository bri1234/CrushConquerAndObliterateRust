//! Portable acceptance run. Exercise the live command panel, then verify its recording.
use crate::{Match, Phase, command};
use bevy::prelude::*;
use cco_core::{Outcome, Product};
use std::{fs, io::Write};

/// Install only for the explicit release check. Normal matches keep real time.
pub fn install(app: &mut App, playback: bool) {
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(200),
    ))
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_systems(Update, verify.after(command::panel));
    if !playback {
        app.add_systems(Update, play.before(command::panel));
    }
}

/// Supply shortcuts through the same path as a manual skirmish.
fn play(game: Res<Match>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    keys.reset_all();
    let key = if game.phase == Phase::Setup {
        KeyCode::Enter
    } else {
        let side = &game.replay.world().skirmish().unwrap().sides[0];
        let [first, second] = side.faction.rules().opening;
        let shortcut = |item| {
            if item == Product::Factory {
                KeyCode::Digit2
            } else {
                KeyCode::Digit1
            }
        };
        match game.replay.world().tick() {
            1 => shortcut(first),
            t if t == 2 + u32::from(side.duration(first)) => shortcut(second),
            38 | 56 | 95 | 136 | 164 | 191 if side.blocked(Product::Striker).is_none() => {
                KeyCode::Digit4
            }
            121 => KeyCode::KeyQ,
            _ => return,
        }
    };
    keys.press(key);
}

/// Print a stable verification line and save a new replay only for the live run.
fn verify(game: Res<Match>, mut exit: MessageWriter<AppExit>, mut frames: Local<u32>) {
    if game.phase != Phase::Results {
        return;
    }
    *frames += 1;
    if *frames != 30 {
        return;
    }
    let world = game.replay.world();
    if world.skirmish().and_then(|b| b.result) != Some(Outcome::Winner(0)) {
        error!("Unexpected skirmish result");
        exit.write(AppExit::error());
        return;
    }
    if !game.playback {
        let bytes = game.replay.completed_recording().unwrap();
        if let Err(e) =
            fs::File::create_new("target/skirmish.json").and_then(|mut file| file.write_all(&bytes))
        {
            error!("Cannot save acceptance replay: {e}");
            exit.write(AppExit::error());
            return;
        }
    }
    println!(
        "VERIFIED blue tick={} hash={:016x}",
        world.tick(),
        game.replay.state_hash()
    );
    exit.write(AppExit::Success);
}
