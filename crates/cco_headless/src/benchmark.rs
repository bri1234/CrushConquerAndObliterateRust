//! Timed release workloads for the real fixed-step simulation. No renderer or I/O in samples.
use cco_core::{Formation, Map, Replay, SIDE, Spawn, Tile};
use std::{error::Error, hint::black_box, time::Instant};

/// Pack blue columns on the left of a flat map. The last row holds the red observer.
fn formation(count: u32, rows: u8, wall: bool) -> Result<Replay, Box<dyn Error>> {
    let mut spawns = vec![];
    for index in 0..count {
        let x = u8::try_from(index / u32::from(rows))?;
        let y = (index % u32::from(rows)) as u8;
        spawns.push(Spawn {
            owner: 0,
            at: Tile(x, y),
        });
    }
    spawns.push(Spawn {
        owner: 1,
        at: Tile(23, 23),
    });
    let mut terrain = vec!["........................"; usize::from(SIDE)];
    if wall {
        for row in &mut terrain[2..21] {
            *row = "............#...........";
        }
    }
    let doc = serde_json::json!({"version":1,"rows":terrain,"bases":[],"spawns":spawns});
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
    report(
        "tick_ms",
        label,
        &mut samples,
        expected.ok_or("no benchmark samples")?,
    );
    Ok(())
}

/// Nearest-rank percentiles across measured iterations.
fn report(unit: &str, label: &str, samples: &mut [f64], hash: u64) {
    samples.sort_unstable_by(f64::total_cmp);
    let at = |p: usize| samples[(samples.len() * p).div_ceil(100) - 1];
    println!(
        "BENCH {unit} {label} n={} p50={:.4} p95={:.4} p99={:.4} hash={:016x}",
        samples.len(),
        at(50),
        at(95),
        at(99),
        hash
    );
}

/// Time slot assignment and movement separately. A board has 576 tiles, so
/// aggregate workloads run complete boards sequentially on the same thread.
fn group_orders(label: &str, count: u32, boards: usize, wall: bool) -> Result<(), Box<dyn Error>> {
    let ids: Vec<_> = (1..=count).collect();
    let mut plans = Vec::new();
    let mut ticks = Vec::new();
    let mut expected = None;
    for run in 0..11 {
        let mut games = (0..boards)
            .map(|_| formation(count, SIDE, wall))
            .collect::<Result<Vec<_>, _>>()?;
        for i in 0..12 {
            let at = if i < 6 { Tile(22, 12) } else { Tile(1, 12) };
            let shape = [Formation::Compact, Formation::Line, Formation::Column][i % 3];
            let mut planning = 0.;
            let mut movement = 0.;
            for game in &mut games {
                let start = Instant::now();
                let slots = black_box(game.world().formation(0, &ids, at, shape));
                planning += start.elapsed().as_secs_f64() * 1000.;
                if slots.len() != ids.len() {
                    return Err("incomplete formation".into());
                }
                game.march(0, &slots);
                let start = Instant::now();
                let events = black_box(game.step()).ok_or("short march")?;
                movement += start.elapsed().as_secs_f64() * 1000.;
                if !events.is_empty() {
                    return Err("unexpected march event".into());
                }
            }
            if run > 0 {
                plans.push(planning);
                ticks.push(movement);
            }
        }
        for game in games {
            let hash = game.state_hash();
            if expected.replace(hash).is_some_and(|prev| prev != hash) {
                return Err("non-repeatable group orders".into());
            }
        }
    }
    let hash = expected.ok_or("empty group workload")?;
    report("plan_ms", label, &mut plans, hash);
    report("march_ms", label, &mut ticks, hash);
    Ok(())
}

/// Keep historical cases and exercise full formations at three population sizes.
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
        measure(
            name,
            || formation(columns * 16, 16, false),
            columns * 16,
            48,
        )?;
    }
    group_orders("single", 1, 1, true)?;
    group_orders("squad6", 6, 1, true)?;
    group_orders("detour100", 100, 1, true)?;
    for (name, count, boards) in [
        ("units100", 100, 1),
        ("units500", 500, 1),
        ("units1000_2x500", 500, 2),
    ] {
        group_orders(name, count, boards, false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formation_moves_owned_units() {
        let mut game = formation(256, 16, false).unwrap();
        let initial: Vec<_> = game.world().contacts(0).collect();
        assert_eq!(initial.len(), 256);
        game.move_group(&(1..=256).collect::<Vec<_>>(), Tile(23, 8));
        game.step().unwrap();
        assert_ne!(initial, game.world().contacts(0).collect::<Vec<_>>());
    }
}
