//! Frame-loop adapter for a single two-seat match.
use crate::{Match, Phase};
use bevy::prelude::*;
use cco_core::{Event, Map, Replay};
use cco_network::{Role, Session, State, check};
use std::{
    net::SocketAddr,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Presentation state and automatic report destination, outside the simulation.
pub struct Online {
    pub session: Session,
    pub smoke: bool,
    pub archive: Option<String>,
}

impl Match {
    /// Playback and local scenarios use blue's view.
    pub fn player(&self) -> u8 {
        self.network.as_ref().map_or(0, |n| n.session.player())
    }
}

impl Online {
    /// Test automation is opt-in and limited to loopback addresses.
    pub fn open(
        role: Role,
        address: SocketAddr,
        map: Map,
        seed: u64,
        factions: [cco_core::Faction; 2],
    ) -> Result<(Self, Replay), cco_network::Failure> {
        let (mut session, replay) = Session::open_matchup(role, address, map, seed, factions)?;
        let smoke =
            address.ip().is_loopback() && std::env::var("CCO_SMOKE").as_deref() == Ok("network");
        if smoke {
            session.ready();
        }
        Ok((
            Self {
                session,
                smoke,
                archive: None,
            },
            replay,
        ))
    }

    /// The fixed clock can only consume a confirmed pair of input batches.
    pub fn step(&mut self, game: &mut Replay) -> Option<Vec<Event>> {
        let events = self.session.step(game)?;
        if self.smoke
            && let Some(order) = check::demo_order(game, self.session.player())
        {
            assert!(self.session.queue(&[order]));
        }
        Some(events)
    }

    fn save(&self, game: &Replay) -> Result<String, Box<dyn std::error::Error>> {
        let path = format!(
            "target/net-{:?}-{}",
            self.session.report().role,
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()
        );
        std::fs::create_dir_all("target")?;
        check::archive(Path::new(&path), &self.session, game)?;
        println!("Network archive: {path}");
        Ok(path)
    }
}

/// Keep reading through the terminal hash exchange, even when fixed ticks stop.
pub fn poll(mut game: ResMut<Match>) {
    let Match {
        network: Some(link),
        replay,
        phase,
        ..
    } = &mut *game
    else {
        return;
    };
    if link.archive.is_some() {
        return;
    }
    link.session.poll(replay);
    *phase = match link.session.state() {
        State::Running => Phase::Running,
        State::Complete => Phase::Results,
        State::Failed => Phase::Setup,
        _ => return,
    };
    if matches!(link.session.state(), State::Complete | State::Failed) {
        if let Some(message) = &link.session.report().error {
            error!("Match stopped: {message}");
        }
        link.archive = Some(link.save(replay).unwrap_or_else(|e| {
            error!("Could not archive network match: {e}");
            "Archive failed".into()
        }));
    }
}
