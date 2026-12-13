//! Offline AI tools, map checks and human-readable replay inspection.
use super::read;
use cco_ai::{BOTS, LEVELS, Profile, league};
use cco_core::{
    Map, Replay,
    landscape::{Kind, MapFile},
};
use std::{error::Error, ffi::OsString, fs, io::Write, path::Path};

const USAGE: &str = "--benchmark | --net-check NEW_DIR [DELAY_MS] | --generate SEED NEW_FILE [WIDTH HEIGHT] | --prepare LAYOUT NEW_FILE | --map FILE | --inspect RECORDING [TICK] | [--factions BLUE_ID RED_ID] --duel BLUE RED SEED LEVEL NEW_DIR [MAP] | --tournament SEED ROUNDS LEVEL [MAP] | --train BOT SEED ROUNDS LEVEL NEW_DIR [MAP]";

/// Load a profile from a bot name or an explicitly provided trained JSON file.
fn profile(arg: &str) -> Result<Profile, Box<dyn Error>> {
    if let Some(bot) = BOTS
        .into_iter()
        .find(|b| format!("{b:?}").eq_ignore_ascii_case(arg))
    {
        return Ok(bot.into());
    }
    let p: Profile = serde_json::from_slice(&read(Path::new(arg))?)?;
    Ok(p.validate()?)
}

/// Create a fresh output directory so existing league evidence is never overwritten.
fn output(name: &str) -> Result<&Path, Box<dyn Error>> {
    let dir = Path::new(name);
    fs::create_dir(dir)?;
    Ok(dir)
}

/// Parse small positional commands separately from legacy replay execution.
pub fn run(mode: OsString, values: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = values
        .iter()
        .map(|s| s.to_str().ok_or("expected Unicode arguments"))
        .collect::<Result<_, _>>()?;
    let (factions, mode, args) = if mode == "--factions" {
        let [blue, red, "--duel", rest @ ..] = args.as_slice() else {
            return Err(USAGE.into());
        };
        (
            [
                cco_core::Faction::parse(blue)?,
                cco_core::Faction::parse(red)?,
            ],
            Some("--duel"),
            rest,
        )
    } else {
        (cco_core::MIRROR, mode.to_str(), args.as_slice())
    };
    let map = |i: usize| -> Result<Map, Box<dyn Error>> {
        match args.get(i) {
            Some(path) if path.starts_with("random:") => {
                Ok(Map::arena(path["random:".len()..].parse()?))
            }
            Some(path) => Ok(MapFile::parse(&read(Path::new(path))?)?.into_battle()?),
            None => Ok(Map::basin()),
        }
    };
    let skill = |name: &str| {
        LEVELS
            .into_iter()
            .find(|s| format!("{s:?}").eq_ignore_ascii_case(name))
            .ok_or("expected minimal, low, normal, high or extreme")
    };
    match mode {
        Some("--benchmark") if args.is_empty() => super::benchmark::run()?,
        Some("--net-check") if (1..=2).contains(&args.len()) => {
            let millis = args.get(1).map(|s| s.parse()).transpose()?.unwrap_or(5u64);
            cco_network::check::loopback(
                Path::new(args[0]),
                std::time::Duration::from_millis(millis),
            )?;
        }
        Some("--generate") if matches!(args.len(), 2 | 4) => {
            let seed = args[0].parse()?;
            let arena = if args.len() == 4 {
                Map::rectangle(seed, args[2].parse()?, args[3].parse()?)?
            } else {
                Map::arena(seed)
            };
            for p in 0..=1 {
                cco_ai::Analysis::scan(&arena, p)?;
            }
            fs::File::create_new(args[1])?.write_all(&arena.document())?;
            println!("Saved skirmish map for seed {seed} to {}", args[1]);
        }
        Some("--prepare") if args.len() == 2 => {
            let MapFile::Layout(layout) = MapFile::parse(&read(Path::new(args[0]))?)? else {
                return Err("expected version 2 landscape".into());
            };
            let arena = layout.skirmish()?;
            let camps = arena.validate_duel()?;
            let mut distance = 0;
            let mut extra = 0;
            for p in 0..=1 {
                distance = cco_ai::Analysis::scan(&arena, p)?.distance;
                let well = camps.well(p);
                if !layout.landmarks().iter().any(|m| {
                    m.kind == Kind::Oil && m.at.map(|c| (c / 256) as u8) == [well.0, well.1]
                }) {
                    extra += 1;
                }
            }
            fs::File::create_new(args[1])?.write_all(&arena.document())?;
            let [w, h] = arena.dimensions();
            println!(
                "Prepared {w} x {h}  blue={:?}  red={:?}  ground_distance={distance}  added_wells={extra}",
                camps.home(0),
                camps.home(1)
            );
        }
        Some("--map") if args.len() == 1 => {
            let file = if args[0].starts_with("random:") {
                MapFile::Battle(map(0)?)
            } else {
                MapFile::parse(&read(Path::new(args[0]))?)?
            };
            let layout = match file {
                MapFile::Battle(map) => map,
                MapFile::Layout(m) => {
                    let [w, h] = m.dimensions();
                    let starts = m
                        .landmarks()
                        .iter()
                        .filter(|l| l.kind == Kind::Start)
                        .count();
                    let oil = m.landmarks().len() - starts;
                    let regions = m.regions(1);
                    println!(
                        "Valid landscape {w} x {h}  starts={starts}  oil={oil}  ground_regions={}  traversable_cells={}",
                        regions.len(),
                        regions.iter().sum::<usize>()
                    );
                    return Ok(());
                }
            };
            let mut r = Replay::battlefield(layout, 9)?;
            let w = r.world();
            let layout = w.map().unwrap();
            let n = layout.spawns().len();
            let bases = layout.bases().len();
            for _ in 0..10 {
                r.step().unwrap();
            }
            println!(
                "valid map: {n} units, {bases} bases, tick 10, hash {:016x}",
                r.state_hash()
            );
        }
        Some("--inspect") if (1..=2).contains(&args.len()) => {
            let mut r = Replay::parse(&read(Path::new(args[0]))?)?;
            let limit = args.get(1).map(|s| s.parse::<u32>()).transpose()?;
            while !r.finished() && limit.is_none_or(|t| r.world().tick() < t) {
                let events = r.step().unwrap();
                if !events.is_empty() {
                    println!("{} {events:?}", r.world().tick());
                }
            }
            if limit.is_some_and(|t| t != r.world().tick()) {
                return Err("tick outside replay".into());
            }
            println!("tick={} hash={:016x}", r.world().tick(), r.state_hash());
            if let Some(b) = r.world().skirmish() {
                println!("result={:?}", b.result);
                for (p, s) in b.sides.iter().enumerate() {
                    println!(
                        "player={p} faction={:?} hq={} credits={} delivered={} queue={:?} contacts={:?}",
                        s.faction,
                        s.hq,
                        s.credits(),
                        s.delivered,
                        s.queue,
                        r.world().contacts(p as u8).collect::<Vec<_>>()
                    );
                }
            }
        }
        Some("--duel") if (5..=6).contains(&args.len()) => {
            let profiles = [profile(args[0])?, profile(args[1])?];
            let log = league::matchup(
                &map(5)?,
                args[2].parse()?,
                profiles,
                skill(args[3])?,
                true,
                factions,
            )?;
            let dir = output(args[4])?;
            fs::write(dir.join("match.json"), log.commands)?;
            fs::write(
                dir.join("profiles.json"),
                serde_json::to_vec_pretty(&profiles)?,
            )?;
            fs::write(
                dir.join("result.json"),
                serde_json::to_vec_pretty(&log.result)?,
            )?;
            let mut file = fs::File::create_new(dir.join("decisions.jsonl"))?;
            for d in log.decisions {
                writeln!(file, "{}", serde_json::to_string(&d)?)?;
            }
            println!("{}", serde_json::to_string(&log.result)?);
        }
        Some("--tournament") if (3..=4).contains(&args.len()) => {
            let rows = league::tournament(
                &map(3)?,
                args[0].parse()?,
                args[1].parse()?,
                skill(args[2])?,
            )?;
            for row in &rows {
                println!("{}", serde_json::to_string(row)?)
            }
            for bot in BOTS {
                let (mut wins, mut draws, mut losses) = (0, 0, 0);
                for r in rows.iter().filter(|r| r.bots.contains(&bot)) {
                    match r.outcome {
                        cco_core::Outcome::Draw => draws += 1,
                        cco_core::Outcome::Winner(p) if r.bots[p as usize] == bot => wins += 1,
                        _ => losses += 1,
                    }
                }
                println!(
                    "{}",
                    serde_json::json!({"bot":bot,"wins":wins,"draws":draws,"losses":losses,"points":wins*3+draws})
                );
            }
        }
        Some("--train") if (5..=6).contains(&args.len()) => {
            let bot = BOTS
                .into_iter()
                .find(|b| format!("{b:?}").eq_ignore_ascii_case(args[0]))
                .ok_or("unknown bot")?;
            let arena = map(5)?;
            let seed = args[1].parse()?;
            let rounds = args[2].parse()?;
            let level = skill(args[3])?;
            let (scores, validation) = league::train(&arena, bot, seed, rounds, level)?;
            let dir = output(args[4])?;
            fs::write(
                dir.join("run.json"),
                serde_json::to_vec_pretty(
                    &serde_json::json!({"map":arena,"bot":bot,"seed":seed,"rounds":rounds,"difficulty":level,"validation_seed":seed.wrapping_add(rounds.into())}),
                )?,
            )?;
            fs::write(dir.join("scores.json"), serde_json::to_vec_pretty(&scores)?)?;
            fs::write(
                dir.join("profile.json"),
                serde_json::to_vec_pretty(&validation.profile)?,
            )?;
            fs::write(
                dir.join("validation.json"),
                serde_json::to_vec_pretty(&validation)?,
            )?;
            println!("{}", serde_json::to_string(&validation)?);
        }
        Some("--help") => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
