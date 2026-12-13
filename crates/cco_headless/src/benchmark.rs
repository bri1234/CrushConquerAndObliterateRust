//! Timed release workloads for the real fixed-step simulation. No renderer or I/O in samples.
use cco_core::{Map, Replay, Spawn, Tile};
use std::{error::Error, hint::black_box, time::Instant};

/// Pack blue columns on the left of a flat map. The last row holds the red observer.
fn formation(columns: u8) -> Result<Replay, Box<dyn Error>> {
    let mut spawns = vec![];
    for x in 0..columns {
        for y in 0..16 {
            spawns.push(Spawn {
                owner: 0,
                at: Tile(x, y),
            });
        }
    }
    spawns.push(Spawn {
        owner: 1,
        at: Tile(23, 23),
    });
    let doc = serde_json::json!({"version":1,"rows":vec!["........................";24],"bases":[],"spawns":spawns});
    let map = Map::parse(&serde_json::to_vec(&doc)?)?;
    Ok(Replay::battlefield(map, 9)?)
}

/// Print nearest-rank percentiles. Include simulation dispatch, exclude input generation.
fn measure(
    label: &str,
    mut create: impl FnMut() -> Result<Replay, Box<dyn Error>>,
    movers: u32,
    steps: usize,
) -> Result<(), Box<dyn Error>> {
    let ids: Vec<_> = (1..=movers).collect();
    let mut samples = Vec::new();
    let mut expected = None;
    for run in 0..11 {
        let mut game = create()?;
        for tick in 0..steps {
            if movers > 0 {
                game.move_group(&ids, Tile(if tick % 24 < 12 { 23 } else { 0 }, 8));
            }
            let start = Instant::now();
            let events = black_box(game.step()).ok_or("short benchmark match")?;
            let elapsed = start.elapsed().as_secs_f64() * 1000.;
            black_box(events);
            if run > 0 {
                samples.push(elapsed);
            }
        }
        let hash = game.state_hash();
        if expected.replace(hash).is_some_and(|prev| prev != hash) {
            return Err("non-repeatable workload".into());
        }
    }
    samples.sort_unstable_by(f64::total_cmp);
    let at = |p: usize| samples[(samples.len() * p).div_ceil(100) - 1];
    println!(
        "BENCH tick_ms {label} n={} p50={:.4} p95={:.4} p99={:.4} hash={:016x}",
        samples.len(),
        at(50),
        at(95),
        at(99),
        expected.unwrap()
    );
    Ok(())
}

/// Time one complete duel and two increasingly congested navigation workloads.
pub fn run() -> Result<(), Box<dyn Error>> {
    measure(
        "duel",
        || {
            Ok(Replay::parse(include_bytes!(
                "../../../fixtures/network.json"
            ))?)
        },
        0,
        180,
    )?;
    for (name, columns) in [("group96", 6), ("crowd256", 16)] {
        measure(name, || formation(columns), u32::from(columns) * 16, 48)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formation_moves_owned_units() {
        let mut game = formation(16).unwrap();
        let initial: Vec<_> = game.world().contacts(0).collect();
        assert_eq!(initial.len(), 256);
        game.move_group(&(1..=256).collect::<Vec<_>>(), Tile(23, 8));
        game.step().unwrap();
        assert_ne!(initial, game.world().contacts(0).collect::<Vec<_>>());
    }
}
