//! One portable offline save. Replaying a bounded battle rebuilds the world
//! and commander together. The saved file never names an external map path.
use super::{Arena, Controls, Intent, Match, Opponent, Phase};
use bevy::prelude::*;
use cco_core::{Difficulty, Replay};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const LIMIT: u64 = 32 * 1024 * 1024;

/// Independent of F9 and network archives. Tests inject a private slot.
#[derive(Resource)]
pub(crate) struct Slot(pub(crate) PathBuf);

impl Default for Slot {
    fn default() -> Self {
        Self("saves/quick.json".into())
    }
}

#[derive(Serialize, Deserialize)]
enum Source {
    Basin,
    Random,
    Document(String),
}

/// The recording keeps its original horizon and any pending blue orders.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    version: u8,
    tick: u32,
    hash: u64,
    source: Source,
    bot: Option<cco_ai::Bot>,
    slow: bool,
    recording: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    data: Save,
    checksum: [u8; 32],
}

impl Save {
    fn encode(game: &Match, slow: bool) -> Result<Vec<u8>> {
        let data = Self {
            version: 1,
            tick: game.replay.world().tick(),
            hash: game.replay.state_hash(),
            source: match &game.opponent.arena {
                Arena::Basin => Source::Basin,
                Arena::Random(_) => Source::Random,
                Arena::Document(_, name) => Source::Document(name.clone()),
            },
            bot: game.opponent.strategy,
            slow,
            recording: String::from_utf8(game.replay.recording())?,
        };
        let checksum = data.checksum()?;
        Ok(serde_json::to_vec(&File { data, checksum })?)
    }

    fn checksum(&self) -> Result<[u8; 32]> {
        Ok(Sha256::digest(serde_json::to_vec(self)?).into())
    }

    /// Load into temporary state. No live UI or clock is touched on failure.
    fn decode(bytes: &[u8]) -> Result<(Replay, Opponent, bool)> {
        let File { data, checksum } = serde_json::from_slice(bytes)?;
        if data.version != 1 || data.checksum()? != checksum {
            return Err("unsupported save or damaged file".into());
        }
        let game = Replay::parse(data.recording.as_bytes())?;
        let battle = game.world().skirmish().ok_or("expected a battle")?;
        let map = game.world().map().ok_or("missing map")?;
        let factions = battle.sides.each_ref().map(|s| s.faction);
        let skill = battle.sides[1].skill;
        if data.bot.is_some() != skill.is_some()
            || battle.sides[0].skill != skill.map(|_| Difficulty::Normal)
        {
            return Err("incompatible controllers".into());
        }
        let arena = match data.source {
            Source::Basin if game.seed() == 9 && *map == cco_core::Map::basin() => Arena::Basin,
            Source::Random if data.bot.is_some() && *map == cco_core::Map::arena(game.seed()) => {
                Arena::Random(game.seed())
            }
            Source::Document(name) if data.bot.is_some() && game.seed() == 9 => {
                Arena::Document(map.clone(), name)
            }
            _ => return Err("invalid scenario".into()),
        };
        let mut brain = data
            .bot
            .map(|bot| cco_ai::Commander::for_factions(map, game.seed(), 1, bot.into(), factions))
            .transpose()?;
        let replay = game.resume_battle(data.tick, |r| {
            if let Some(ai) = &mut brain {
                ai.think(r);
            }
        })?;
        if replay.state_hash() != data.hash {
            return Err("state differs at saved tick".into());
        }
        Ok((
            replay,
            Opponent {
                arena,
                factions,
                strategy: data.bot,
                level: skill.unwrap_or_default(),
                brain,
                catalog: None,
            },
            data.slow,
        ))
    }
}

impl Slot {
    /// Write and flush a new sibling before replacing the old save on disk.
    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() as u64 > LIMIT {
            return Err(io::Error::other("save exceeds size limit"));
        }
        if let Some(dir) = self.0.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.0.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&tmp)?;
        let result = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| fs::rename(&tmp, &self.0));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    fn read(&self) -> Result<(Replay, Opponent, bool)> {
        let mut bytes = Vec::new();
        fs::File::open(&self.0)?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err("save exceeds size limit".into());
        }
        Save::decode(&bytes)
    }

    pub(super) fn apply(
        &self,
        action: Intent,
        game: &mut Match,
        controls: &mut Controls,
        clock: &mut Time<Virtual>,
    ) {
        if game.network.is_some() || game.playback || game.replay.world().skirmish().is_none() {
            return;
        }
        match action {
            Intent::Save
                if matches!(game.phase, Phase::Running | Phase::Paused)
                    && !game.replay.finished() =>
            {
                game.feedback = match Save::encode(game, clock.relative_speed() < 1.)
                    .and_then(|b| Ok(self.write(&b)?))
                {
                    Ok(()) => format!("Saved tick {}", game.replay.world().tick()),
                    Err(e) => {
                        warn!("Save failed: {e}");
                        "Save failed".into()
                    }
                };
            }
            Intent::Load if matches!(game.phase, Phase::Setup | Phase::Paused) => match self.read()
            {
                Ok((replay, opponent, slow)) => {
                    game.replay = replay;
                    game.opponent = opponent;
                    game.events.clear();
                    game.previous.clear();
                    game.revision += 1;
                    game.phase = Phase::Paused;
                    game.feedback = format!("Loaded tick {}", game.replay.world().tick());
                    *controls = Controls::new(game.replay.world(), 0);
                    clock.set_relative_speed(if slow { 0.5 } else { 1. });
                    clock.pause();
                }
                Err(e) => {
                    warn!("Load failed: {e}");
                    game.feedback = "Load failed. Check saves/quick.json".into();
                }
            },
            _ => (),
        }
    }
}
