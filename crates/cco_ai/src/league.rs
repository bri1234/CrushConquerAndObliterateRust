//! Reproducible matches, paired tournaments and finite parameter search.
use crate::{BOTS, Bot, Commander, Decision, Profile};
use cco_core::{Difficulty, Faction, MIRROR, Map, Outcome, Replay};
use serde::Serialize;

/// End state and controller configuration for one match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultRow {
    pub seed: u64,
    pub bots: [Bot; 2],
    pub factions: [Faction; 2],
    pub skill: Difficulty,
    pub outcome: Outcome,
    pub ticks: u32,
    pub credits: [u16; 2],
    pub delivered: [u16; 2],
    pub hq: [u16; 2],
    pub hash: String,
}

/// A self-contained recording plus optional per-decision diagnostics.
pub struct MatchLog {
    pub result: ResultRow,
    pub commands: Vec<u8>,
    pub decisions: Vec<Decision>,
}

/// Both planners observe the same tick boundary before either order is executed.
pub fn play(
    map: &Map,
    seed: u64,
    profiles: [Profile; 2],
    skill: Difficulty,
    trace: bool,
) -> Result<MatchLog, &'static str> {
    matchup(map, seed, profiles, skill, trace, MIRROR)
}

/// Play any ordered faction pairing. Player color and strategy remain independent.
pub fn matchup(
    map: &Map,
    seed: u64,
    profiles: [Profile; 2],
    skill: Difficulty,
    trace: bool,
    factions: [Faction; 2],
) -> Result<MatchLog, &'static str> {
    let mut game = Replay::duel(map.clone(), seed, [skill; 2])
        .and_then(|g| g.with_factions(factions))
        .map_err(|_| "invalid duel map")?;
    let mut brains = [
        Commander::for_factions(map, seed, 0, profiles[0], factions)?,
        Commander::for_factions(map, seed, 1, profiles[1], factions)?,
    ];
    let mut decisions = vec![];
    while !game.finished() {
        for bot in &mut brains {
            if let Some(row) = bot.think(&mut game)
                && trace
            {
                decisions.push(row)
            }
        }
        let events = game.step().ok_or("simulation ended early")?;
        if events
            .iter()
            .any(|e| matches!(e, cco_core::Event::Rejected { .. }))
        {
            return Err("unexpected rejected order");
        }
    }
    let battle = game.world().skirmish().unwrap();
    let result = ResultRow {
        seed,
        factions,
        bots: profiles.map(|p| p.bot),
        skill,
        outcome: battle.result.ok_or("no outcome")?,
        ticks: game.world().tick(),
        credits: battle.sides.each_ref().map(|s| s.credits()),
        delivered: battle.sides.each_ref().map(|s| s.delivered),
        hq: battle.sides.each_ref().map(|s| s.hq),
        hash: format!("{:016x}", game.state_hash()),
    };
    Ok(MatchLog {
        result,
        commands: game.completed_recording().unwrap(),
        decisions,
    })
}

/// Home and away pairs share a seed and never depend on container iteration order.
pub fn tournament(
    map: &Map,
    seed: u64,
    rounds: u16,
    skill: Difficulty,
) -> Result<Vec<ResultRow>, &'static str> {
    if rounds == 0 {
        return Err("rounds must be positive");
    }
    let mut rows = vec![];
    for round in 0..rounds {
        for a in BOTS {
            for b in BOTS {
                if a != b {
                    rows.push(
                        play(
                            map,
                            seed.wrapping_add(round.into()),
                            [a.into(), b.into()],
                            skill,
                            false,
                        )?
                        .result,
                    );
                }
            }
        }
    }
    Ok(rows)
}

/// Candidate score across a balanced set of opponent and spawn assignments.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Evaluation {
    pub profile: Profile,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub integrity_margin: i64,
}

/// Evaluate each candidate in both seats against all other strategy families.
fn evaluate(
    map: &Map,
    profile: Profile,
    seed: u64,
    rounds: u16,
    skill: Difficulty,
) -> Result<Evaluation, &'static str> {
    let mut e = Evaluation {
        profile,
        wins: 0,
        draws: 0,
        losses: 0,
        integrity_margin: 0,
    };
    for n in 0..rounds {
        for rival in BOTS.into_iter().filter(|b| *b != profile.bot) {
            for seat in 0..2 {
                let mut pair = [rival.into(); 2];
                pair[seat] = profile;
                let row = play(map, seed.wrapping_add(n.into()), pair, skill, false)?.result;
                match row.outcome {
                    Outcome::Draw => e.draws += 1,
                    Outcome::Winner(i) if i as usize == seat => e.wins += 1,
                    _ => e.losses += 1,
                }
                e.integrity_margin += i64::from(row.hq[seat]) - i64::from(row.hq[1 - seat]);
            }
        }
    }
    Ok(e)
}

/// Sweep wave size and unit mix. Evaluate the best profile on a disjoint seed.
pub fn train(
    map: &Map,
    bot: Bot,
    seed: u64,
    rounds: u16,
    skill: Difficulty,
) -> Result<(Vec<Evaluation>, Evaluation), &'static str> {
    if rounds == 0 {
        return Err("rounds must be positive");
    }
    let base = Profile::from(bot);
    let mut scores = vec![evaluate(map, base, seed, rounds, skill)?];
    for wave in [2, 3, 5] {
        for scout_every in [0, 2, 4] {
            let profile = Profile {
                wave,
                scout_every,
                ..base
            };
            if profile != base {
                scores.push(evaluate(map, profile, seed, rounds, skill)?);
            }
        }
    }
    scores.sort_by_key(|e| std::cmp::Reverse((3 * e.wins + e.draws, e.integrity_margin)));
    let validation = evaluate(
        map,
        scores[0].profile,
        seed.wrapping_add(rounds.into()),
        1,
        skill,
    )?;
    Ok((scores, validation))
}
