//! Repeatable two-seat exercise for headless and graphical smoke tests.
use crate::{Intent, Role, Session, State};
use cco_core::{Action, Map, Product, Replay, Tile};
use std::{error::Error, fs, io::Write, path::Path, time::Duration};

/// Choose the correct opening order for each seat, even in a mixed match.
pub fn demo_order(game: &Replay, player: u8) -> Option<Intent> {
    let side = &game.world().skirmish()?.sides[player as usize];
    let opening = side.faction.rules().opening;
    let tick = game.world().tick();
    if tick == 1 {
        return Some(Intent::Action(Action::Purchase(opening[0])));
    }
    if tick == 2 + u32::from(side.duration(opening[0])) {
        return Some(Intent::Action(Action::Purchase(opening[1])));
    }
    let intent = demonstration(player, tick)?;
    if let Intent::Action(Action::Purchase(item)) = intent
        && side.blocked(item).is_some()
    {
        return None;
    }
    Some(intent)
}

/// Orders are queued immediately after the indicated completed tick.
fn demonstration(player: u8, tick: u32) -> Option<Intent> {
    let action = match (player, tick) {
        (0, 38 | 56 | 95 | 136 | 164 | 191) | (1, 65 | 98 | 150 | 175) => {
            Action::Purchase(Product::Striker)
        }
        (0, 121 | 215 | 300 | 400) | (1, 160 | 270 | 360) => Action::Assault,
        (_, 5) => {
            return Some(Intent::Move {
                unit: 1 + u32::from(player),
                to: if player == 0 {
                    Tile(8, 11)
                } else {
                    Tile(15, 12)
                },
            });
        }
        _ => return None,
    };
    Some(Intent::Action(action))
}

/// Write a collision-free report and, after tick zero, its replay.
pub fn archive(dir: &Path, session: &Session, game: &Replay) -> Result<(), Box<dyn Error>> {
    fs::create_dir(dir)?;
    let write = |name: &str, data: &[u8]| fs::File::create_new(dir.join(name))?.write_all(data);
    write("sync.json", &serde_json::to_vec_pretty(session.report())?)?;
    if let Some(recording) = game.completed_recording() {
        write("match.json", &recording)?;
    }
    Ok(())
}

/// Create two independent local clients. Delay each guest batch before submission.
/// No simulation state or command buffers are shared between the two seats.
pub fn loopback(dir: &Path, delay: Duration) -> Result<(), Box<dyn Error>> {
    if delay > Duration::from_secs(1) {
        return Err("delay must be at most 1000 ms".into());
    }
    fs::create_dir(dir)?;
    let mut host = Session::open(Role::Host, "127.0.0.1:0".parse()?, Map::basin(), 9)?;
    let mut guest = Session::open(Role::Guest, host.0.address(), Map::basin(), 9)?;
    let run = |pair: &mut (Session, Replay), latency: Duration| {
        let (net, game) = pair;
        net.ready();
        loop {
            net.poll(game);
            if matches!(net.state(), State::Failed | State::Complete) {
                break;
            }
            if net.step(game).is_some() {
                if let Some(intent) = demo_order(game, net.player()) {
                    assert!(net.queue(&[intent]));
                }
                std::thread::sleep(latency);
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    };
    std::thread::scope(|scope| {
        scope.spawn(|| run(&mut guest, delay));
        run(&mut host, Duration::ZERO);
    });
    archive(&dir.join("host"), &host.0, &host.1)?;
    archive(&dir.join("guest"), &guest.0, &guest.1)?;
    if !host.0.report().complete || !guest.0.report().complete {
        return Err("incomplete session, see sync.json".into());
    }
    let bytes = host.1.completed_recording().ok_or("empty match")?;
    if Some(&bytes) != guest.1.completed_recording().as_ref() {
        return Err("different recordings".into());
    }
    let mut replay = Replay::parse(&bytes)?;
    for (a, b) in host
        .0
        .report()
        .comparisons
        .iter()
        .zip(&guest.0.report().comparisons)
    {
        if a.tick != replay.world().tick()
            || a.local != replay.state_hash()
            || a.local != b.local
            || a.tick != b.tick
        {
            return Err(format!("replay mismatch at tick {}", a.tick).into());
        }
        replay.step();
    }
    if !replay.finished() || replay.state_hash() != host.1.state_hash() {
        return Err("result mismatch".into());
    }
    println!(
        "Verified {} boundaries at {} ms guest delay. {:?}, tick {}, hash {:016x}",
        host.0.report().comparisons.len(),
        delay.as_millis(),
        replay.world().skirmish().unwrap().result,
        replay.world().tick(),
        replay.state_hash()
    );
    Ok(())
}
