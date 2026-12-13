//! Run, checkpoint and resume deterministic command streams without a display.
mod benchmark;
mod lab;
use cco_core::Replay;
use std::{
    env,
    error::Error,
    fs,
    io::{Read, Write},
    path::Path,
};

/// Constrain external input size before decoding JSON.
fn read(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut bytes = vec![];
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("document exceeds 16 MiB".into());
    }
    Ok(bytes)
}

/// Print completed tick counts and hashes. Never overwrite an existing checkpoint.
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let path = args
        .next()
        .ok_or("usage: cco_headless FILE [--resume SAVE] [--save-at TICK NEW_FILE]")?;
    if path.to_string_lossy().starts_with("--") {
        return lab::run(path, args.collect());
    }
    let mut replay = Replay::parse(&read(Path::new(&path))?)?;
    let mut save = None;
    let mut resumed = false;
    while let Some(flag) = args.next() {
        if flag == "--resume" && !resumed {
            let path = args.next().ok_or("expected checkpoint path")?;
            replay.restore(&read(Path::new(&path))?)?;
            resumed = true;
        } else if flag == "--save-at" && save.is_none() {
            let tick = args
                .next()
                .and_then(|v| v.to_str()?.parse::<u32>().ok())
                .ok_or("expected tick count")?;
            save = Some((tick, args.next().ok_or("expected new checkpoint path")?));
        } else {
            return Err("unknown or repeated option".into());
        }
    }
    loop {
        if let Some((tick, path)) = &save
            && *tick == replay.world().tick()
        {
            fs::File::create_new(path)?.write_all(&replay.snapshot())?;
            return Ok(());
        }
        let Some(events) = replay.step() else { break };
        println!(
            "{} {:016x} {:?}",
            replay.world().tick(),
            replay.state_hash(),
            events
        );
    }
    if let Some(match_state) = replay.world().skirmish() {
        let [a, b] = &match_state.sides;
        println!(
            "result={:?} tick={} credits={},{} delivered={},{} hq={},{}",
            match_state.result,
            replay.world().tick(),
            a.credits(),
            b.credits(),
            a.delivered,
            b.delivered,
            a.hq,
            b.hq
        );
    }
    if save.is_some() {
        return Err("save tick outside remaining replay".into());
    }
    Ok(())
}
