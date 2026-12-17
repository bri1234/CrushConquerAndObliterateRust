//! Two-seat TCP lockstep. Only player intentions cross the wire.
pub mod check;
mod protocol;
#[cfg(test)]
mod tests;
mod wire;
pub use protocol::Intent;
use protocol::{Frame, Identity, Packet, compatible, valid};

use cco_core::{Event, Faction, MIRROR, Map, Replay};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    io,
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};
use wire::Wire;

const PROTOCOL: u16 = 9;
/// Shared fixed rate for the network contract and the graphical client.
pub const TICK_HZ: u8 = 5;
/// Bound total stored orders to keep a complete recording below the CLI's read limit.
const MAX_ORDERS: usize = 120_000;
/// Maximum orders accepted from one player in a single tick.
pub const PER_TICK: usize = 96;

/// The host owns blue. Clients cannot choose another seat inside a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Role {
    Host,
    Guest,
}
impl Role {
    /// Simulation owner assigned by the transport.
    pub fn player(self) -> u8 {
        match self {
            Self::Host => 0,
            Self::Guest => 1,
        }
    }
}

/// One entry per compared boundary including tick zero and the terminal state.
#[derive(Debug, Serialize)]
pub struct Comparison {
    pub tick: u32,
    pub local: u64,
    pub peer: u64,
}

/// The report remains available even after a disconnect or a malformed packet.
#[derive(Debug, Serialize)]
pub struct Report {
    pub role: Role,
    identity: Identity,
    pub comparisons: Vec<Comparison>,
    pub first_divergence: Option<u32>,
    pub rejected: usize,
    pub error: Option<String>,
    pub complete: bool,
}

/// Terminal failures do not skip a tick or substitute empty orders.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("connection closed")]
    Disconnected,
    #[error("network: {0}")]
    Io(#[from] io::Error),
    #[error("invalid message: {0}")]
    Json(#[from] serde_json::Error),
    #[error("protocol error: {0}")]
    Invalid(&'static str),
    #[error("incompatible {0}")]
    Incompatible(&'static str),
    #[error("state mismatch at tick {0}")]
    Diverged(u32),
    #[error("peer timed out")]
    Timeout,
    #[error("invalid match: {0}")]
    Setup(#[from] cco_core::Error),
}

/// States shared by the lobby and the fixed-step simulation driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Listening,
    Negotiating,
    Lobby,
    Running,
    Complete,
    Failed,
}

/// One connection. Poll from the frame loop and call step at most once per fixed tick.
pub struct Session {
    dimensions: [u8; 2],
    address: SocketAddr,
    listener: Option<TcpListener>,
    wire: Option<Wire>,
    state: State,
    local_ready: bool,
    ready_sent: bool,
    peer_ready: bool,
    sent: Option<Frame>,
    received: Option<Frame>,
    pending: Vec<Intent>,
    total: usize,
    progress: Instant,
    report: Report,
}

impl Session {
    /// Open a single peer lobby. Only the initial guest connection can block (up to five seconds).
    pub fn open(
        role: Role,
        address: SocketAddr,
        map: Map,
        seed: u64,
    ) -> Result<(Self, Replay), Failure> {
        Self::open_matchup(role, address, map, seed, MIRROR)
    }

    /// The host and guest must agree on both seats in blue/red order.
    pub fn open_matchup(
        role: Role,
        address: SocketAddr,
        map: Map,
        seed: u64,
        factions: [Faction; 2],
    ) -> Result<(Self, Replay), Failure> {
        let dimensions = map.dimensions();
        let identity_map = format!("{:x}", Sha256::digest(map.document()));
        let game = Replay::multiplayer(map, seed)?.with_factions(factions)?;
        let (replay, snapshot, rules) = game.versions();
        let identity = Identity {
            protocol: PROTOCOL,
            factions,
            replay,
            snapshot,
            map_sha256: identity_map,
            rules: rules.expect("network sessions bind a ruleset"),
            seed,
            tick_hz: TICK_HZ,
            initial: game.state_hash(),
        };
        let mut session = Self {
            dimensions,
            address,
            listener: None,
            wire: None,
            state: State::Listening,
            local_ready: false,
            ready_sent: false,
            peer_ready: false,
            sent: None,
            received: None,
            pending: vec![],
            total: 0,
            progress: Instant::now(),
            report: Report {
                role,
                identity,
                comparisons: vec![],
                first_divergence: None,
                rejected: 0,
                error: None,
                complete: false,
            },
        };
        match role {
            Role::Host => {
                let listener = TcpListener::bind(address)?;
                listener.set_nonblocking(true)?;
                session.address = listener.local_addr()?;
                session.listener = Some(listener);
            }
            Role::Guest => session.attach(TcpStream::connect_timeout(
                &address,
                Duration::from_secs(5),
            )?)?,
        }
        Ok((session, game))
    }

    /// Attach exactly one peer, then close the listening port.
    fn attach(&mut self, stream: TcpStream) -> Result<(), Failure> {
        self.listener = None;
        let mut wire = Wire::new(stream)?;
        wire.send(&Packet::Hello(self.report.identity.clone()))?;
        self.wire = Some(wire);
        self.state = State::Negotiating;
        self.progress = Instant::now();
        Ok(())
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn player(&self) -> u8 {
        self.report.role.player()
    }
    pub fn report(&self) -> &Report {
        &self.report
    }
    pub fn local_ready(&self) -> bool {
        self.local_ready
    }
    pub fn peer_ready(&self) -> bool {
        self.peer_ready
    }

    /// Display a waiting indicator only for a noticeable stall.
    pub fn waiting(&self) -> bool {
        self.state == State::Running
            && self.received.is_none()
            && self.progress.elapsed() > Duration::from_secs(1)
    }

    /// Consent can be given before a peer arrives. No orders are sent before negotiation.
    pub fn ready(&mut self) {
        self.local_ready = true;
    }

    /// Queue local input for the next unsealed batch. A group is accepted atomically.
    pub fn queue(&mut self, orders: &[Intent]) -> bool {
        if self.state != State::Running
            || orders.len() > PER_TICK - self.pending.len()
            || !valid(orders, self.dimensions)
        {
            return false;
        }
        self.pending.extend_from_slice(orders);
        true
    }

    /// Progress handshake, I/O and hash confirmation without waiting on the UI thread.
    pub fn poll(&mut self, game: &Replay) {
        if matches!(self.state, State::Failed | State::Complete) {
            return;
        }
        if let Err(e) = self.pump(game) {
            self.report.error = Some(e.to_string());
            self.state = State::Failed;
            self.wire = None;
            self.listener = None;
        }
    }

    /// Accept at most one peer, then process bounded protocol transitions.
    fn pump(&mut self, game: &Replay) -> Result<(), Failure> {
        if let Some(listener) = &self.listener {
            match listener.accept() {
                Ok((s, _)) => self.attach(s)?,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e.into()),
            }
        }
        let wait = if self.state == State::Lobby { 120 } else { 15 };
        if self.progress.elapsed() > Duration::from_secs(wait) {
            return Err(Failure::Timeout);
        }
        let wire = self.wire.as_mut().unwrap();
        wire.flush()?;
        if self.received.is_none()
            && let Some(message) = wire.receive()?
        {
            self.progress = Instant::now();
            match (self.state, message) {
                (State::Negotiating, Packet::Hello(id)) => {
                    compatible(&self.report.identity, &id)?;
                    self.state = State::Lobby;
                }
                (State::Lobby, Packet::Ready) if !self.peer_ready => self.peer_ready = true,
                (State::Running, Packet::Batch(frame)) => {
                    if frame.tick != game.world().tick() {
                        return Err(Failure::Invalid("duplicate, late or future tick"));
                    }
                    if !valid(&frame.orders, self.dimensions)
                        || frame.terminal && !frame.orders.is_empty()
                    {
                        return Err(Failure::Invalid("invalid orders"));
                    }
                    self.received = Some(frame);
                }
                _ => return Err(Failure::Invalid("unexpected message")),
            }
        }
        if self.state == State::Lobby && self.local_ready && !self.ready_sent && wire.idle() {
            wire.send(&Packet::Ready)?;
            self.ready_sent = true;
            self.progress = Instant::now();
        }
        if self.state == State::Lobby && self.ready_sent && self.peer_ready {
            self.state = State::Running;
        }
        if self.state != State::Running || !wire.idle() {
            return Ok(());
        }
        if self.sent.is_none() {
            let orders = if game.finished() {
                vec![]
            } else {
                std::mem::take(&mut self.pending)
            };
            let packet = Packet::Batch(Frame {
                tick: game.world().tick(),
                hash: game.state_hash(),
                terminal: game.finished(),
                orders,
            });
            wire.send(&packet)?;
            let Packet::Batch(frame) = packet else {
                unreachable!()
            };
            self.sent = Some(frame);
        }
        if !wire.idle() {
            return Ok(());
        }
        if let (Some(a), Some(b)) = (&self.sent, &self.received)
            && self.report.comparisons.len() == a.tick as usize
        {
            self.report.comparisons.push(Comparison {
                tick: a.tick,
                local: a.hash,
                peer: b.hash,
            });
            if a.hash != b.hash || a.terminal != b.terminal {
                self.report.first_divergence = Some(a.tick);
                return Err(Failure::Diverged(a.tick));
            }
            self.total += a.orders.len() + b.orders.len();
            if self.total > MAX_ORDERS {
                return Err(Failure::Invalid("recording capacity exceeded"));
            }
            if a.terminal {
                self.report.complete = true;
                self.state = State::Complete;
            }
        }
        Ok(())
    }

    /// Advance once only after the two current boundaries have matched.
    pub fn step(&mut self, game: &mut Replay) -> Option<Vec<Event>> {
        if self.state != State::Running
            || self.report.comparisons.len() != game.world().tick() as usize + 1
        {
            return None;
        }
        let local = self.sent.take()?;
        let remote = self.received.take()?;
        let mut frames = [local, remote];
        if self.player() == 1 {
            frames.swap(0, 1)
        }
        for (seat, frame) in frames.into_iter().enumerate() {
            for intent in frame.orders {
                match intent {
                    Intent::Action(a) => game.issue(seat as u8, a),
                    Intent::Waypoint { unit, to } => game.waypoint(seat as u8, &[(unit, to)]),
                    Intent::Stop { unit } => game.stop(seat as u8, &[unit]),
                    Intent::March { unit, to } => game.march(seat as u8, &[(unit, to)]),
                    Intent::Move { unit, to } => game.direct(seat as u8, &[unit], to),
                }
            }
        }
        let events = game.step()?;
        self.report.rejected += events
            .iter()
            .filter(|e| matches!(e, Event::Rejected { .. }))
            .count();
        Some(events)
    }
}
