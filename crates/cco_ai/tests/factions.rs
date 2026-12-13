//! Test each strategy on each seat without conflating strategy and faction.
use cco_ai::{BOTS, league};
use cco_core::{Difficulty, Faction, Map, Replay};

#[test]
fn every_strategy_completes_every_ordered_pair() {
    for a in Faction::ALL {
        for b in Faction::ALL {
            let pair = [a, b];
            for (i, &bot) in BOTS.iter().enumerate() {
                let rival = BOTS[(i + 1) % BOTS.len()];
                let log = league::matchup(
                    &Map::basin(),
                    9,
                    [bot.into(), rival.into()],
                    Difficulty::Normal,
                    true,
                    pair,
                )
                .unwrap();
                for (p, faction) in pair.into_iter().enumerate() {
                    let opening: Vec<_> = log
                        .decisions
                        .iter()
                        .filter(|d| usize::from(d.player) == p)
                        .filter_map(|d| d.product)
                        .take(2)
                        .collect();
                    assert_eq!(opening, faction.rules().opening);
                    assert!(log.result.delivered[p] > 0);
                }
                let mut replay = Replay::parse(&log.commands).unwrap();
                while replay.step().is_some() {}
                let battle = replay.world().skirmish().unwrap();
                assert_eq!(battle.result, Some(log.result.outcome));
                assert_eq!(battle.sides.each_ref().map(|s| s.faction), pair);
                assert_eq!(format!("{:016x}", replay.state_hash()), log.result.hash);
            }
        }
    }
}
