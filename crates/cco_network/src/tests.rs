//! Protocol regression tests using real, independent loopback sockets.
use super::*;
use cco_core::{Action, Brush, Product, SIDE, Terrain, Tile};

struct Pair {
    host: Session,
    blue: Replay,
    guest: Session,
    red: Replay,
}

impl Pair {
    fn new(map: Map) -> Self {
        Self::matchup(map, MIRROR, MIRROR)
    }

    fn matchup(map: Map, a: [Faction; 2], b: [Faction; 2]) -> Self {
        Self::on_maps(Map::basin(), map, 9, a, b)
    }

    /// Each peer resolves its map locally before exchanging identities.
    fn on_maps(host_map: Map, map: Map, seed: u64, a: [Faction; 2], b: [Faction; 2]) -> Self {
        let (host, blue) = Session::open_matchup(
            Role::Host,
            "127.0.0.1:0".parse().unwrap(),
            host_map,
            seed,
            a,
        )
        .unwrap();
        let (guest, red) =
            Session::open_matchup(Role::Guest, host.address(), map, seed, b).unwrap();
        Self {
            host,
            blue,
            guest,
            red,
        }
    }

    fn until(&mut self, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{:?} {:?}",
                self.host.report,
                self.guest.report
            );
            self.host.poll(&self.blue);
            self.guest.poll(&self.red);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn running() -> Self {
        let mut p = Self::new(Map::basin());
        p.host.ready();
        p.guest.ready();
        p.until(|p| p.host.state == State::Running && p.guest.state == State::Running);
        p
    }

    fn advance(&mut self) {
        let tick = self.blue.world().tick() as usize;
        self.until(|p| {
            p.host.report.comparisons.len() > tick && p.guest.report.comparisons.len() > tick
        });
        self.host.step(&mut self.blue).unwrap();
        self.guest.step(&mut self.red).unwrap();
    }
}

#[test]
fn start_requires_two_votes_and_every_step_needs_two_batches() {
    let mut p = Pair::new(Map::basin());
    p.host.ready();
    p.until(|p| p.guest.peer_ready());
    assert_eq!(p.host.state(), State::Lobby);
    assert!(p.guest.step(&mut p.red).is_none());
    p.guest.ready();
    p.advance();
    p.host.poll(&p.blue);
    assert!(p.host.step(&mut p.blue).is_none());
    assert_eq!(p.blue.world().tick(), 1);
    p.host.progress = Instant::now() - Duration::from_secs(2);
    assert!(p.host.waiting());
    p.host.progress = Instant::now() - Duration::from_secs(16);
    p.host.poll(&p.blue);
    assert_eq!(p.host.report.error.as_deref(), Some("peer timed out"));
    p.until(|p| p.guest.state == State::Failed || p.guest.report.comparisons.len() == 2);
    if p.guest.state == State::Running {
        p.guest.step(&mut p.red).unwrap();
        p.until(|p| p.guest.state == State::Failed);
    }
    assert!(p.guest.report.error.is_some());
}

#[test]
fn incompatible_content_never_starts() {
    let mut map = Map::basin();
    map.edit(Tile(7, 3), Brush::Paint(Terrain::Water)).unwrap();
    for (mut p, problem) in [
        (Pair::new(map), "map"),
        (
            Pair::on_maps(Map::arena(42), Map::arena(43), 42, MIRROR, MIRROR),
            "map",
        ),
        (
            Pair::matchup(
                Map::basin(),
                [Faction::Series9, Faction::Relay],
                [Faction::Relay, Faction::Series9],
            ),
            "factions",
        ),
        (Pair::new(Map::basin()), "protocol"),
        (Pair::new(Map::basin()), "ruleset"),
        (Pair::new(Map::basin()), "recording format"),
    ] {
        let identity = &mut p.host.report.identity;
        match problem {
            "protocol" => identity.protocol += 1,
            "ruleset" => identity.rules += 1,
            "recording format" => identity.replay += 1,
            _ => {}
        }
        p.host.ready();
        p.guest.ready();
        p.until(|p| p.guest.state() == State::Failed);
        assert_eq!(
            p.guest.report.error,
            Some(format!("incompatible {problem}"))
        );
        assert!(p.guest.report.comparisons.is_empty());
        assert_eq!(p.red.world().tick(), 0);
    }
}

#[test]
fn detect_first_divergent_tick_on_both_seats() {
    let mut p = Pair::running();
    p.advance();
    p.advance();
    p.blue.issue(0, Action::Purchase(Product::Converter));
    p.advance();
    p.until(|p| p.host.state == State::Failed && p.guest.state == State::Failed);
    for seat in [&p.host, &p.guest] {
        assert_eq!(seat.report.first_divergence, Some(3));
        assert_eq!(seat.report.comparisons.len(), 4);
    }
    assert!(p.host.step(&mut p.blue).is_none());
}

#[test]
fn reject_duplicate_future_and_malformed_batches() {
    let invalid = Intent::Move {
        unit: 1,
        to: Tile(SIDE, 0),
    };
    for (tick, orders) in [
        (0, vec![]),
        (2, vec![]),
        (1, vec![invalid.clone()]),
        (1, vec![Intent::Action(Action::Assault); PER_TICK + 1]),
    ] {
        let mut p = Pair::running();
        p.advance();
        assert!(!p.guest.queue(std::slice::from_ref(&invalid)));
        p.guest
            .wire
            .as_mut()
            .unwrap()
            .send(&Packet::Batch(Frame {
                tick,
                orders,
                hash: p.red.state_hash(),
                terminal: false,
            }))
            .unwrap();
        p.until(|p| p.host.state == State::Failed);
        assert!(p.host.report.error.unwrap().starts_with("protocol error"));
        assert_eq!(p.blue.world().tick(), 1);
    }
}

#[test]
fn wrong_owner_rejected_deterministically_and_checkpoint_version_bound() {
    let mut p = Pair::running();
    p.advance();
    assert!(p.host.queue(&[Intent::Move {
        unit: 2,
        to: Tile(8, 11)
    }]));
    p.advance();
    assert_eq!(p.host.report.rejected, 1);
    assert_eq!(p.guest.report.rejected, 1);
    let bytes = p.blue.completed_recording().unwrap();
    assert_eq!(bytes, p.red.completed_recording().unwrap());
    let mut replay = Replay::parse(&bytes).unwrap();
    replay.step();
    let snap = replay.snapshot();
    let mut restored = Replay::parse(&bytes).unwrap();
    restored.restore(&snap).unwrap();
    restored.step();
    assert_eq!(restored.state_hash(), p.blue.state_hash());
    for key in ["ruleset", "version"] {
        let mut bad: serde_json::Value = serde_json::from_slice(&snap).unwrap();
        bad[key] = 999.into();
        assert!(
            restored
                .restore(&serde_json::to_vec(&bad).unwrap())
                .is_err()
        );
        let mut bad: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        bad[key] = 99.into();
        assert!(Replay::parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
}

#[test]
fn delayed_match_and_replay_agree_at_every_boundary() {
    let dir = std::env::temp_dir().join(format!(
        "cco-lockstep-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    check::loopback(&dir, Duration::from_millis(2)).unwrap();
    for seat in ["host", "guest"] {
        let seat = dir.join(seat);
        let recording = std::fs::read(seat.join("match.json")).unwrap();
        assert_eq!(
            recording,
            include_bytes!("../../../fixtures/v4-network.json").as_slice()
        );
        let mut game = Replay::parse(&recording).unwrap();
        while game.step().is_some() {}
        assert_eq!(game.world().tick(), 195);
        assert_eq!(game.state_hash(), 0x1798_b2b7_da4f_221d);
        std::fs::remove_file(seat.join("match.json")).unwrap();
        std::fs::remove_file(seat.join("sync.json")).unwrap();
        std::fs::remove_dir(seat).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn fragmented_hello_and_oversized_length_are_bounded() {
    use std::io::Write;
    let (mut host, game) =
        Session::open(Role::Host, "127.0.0.1:0".parse().unwrap(), Map::basin(), 9).unwrap();
    let mut peer = TcpStream::connect(host.address()).unwrap();
    let bytes = serde_json::to_vec(&Packet::Hello(host.report.identity.clone())).unwrap();
    let header = (bytes.len() as u32).to_be_bytes();
    for part in [&header[..2], &header[2..], &bytes[..1]] {
        peer.write_all(part).unwrap();
        host.poll(&game);
        assert_eq!(host.state, State::Negotiating);
    }
    peer.write_all(&bytes[1..]).unwrap();
    peer.write_all(&u32::MAX.to_be_bytes()).unwrap();
    let start = Instant::now();
    while host.state != State::Failed {
        assert!(start.elapsed() < Duration::from_secs(5));
        host.poll(&game);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        host.report.error.as_deref(),
        Some("protocol error: invalid message length")
    );
}

#[test]
fn every_pair_completes_with_matching_replay_and_no_rejected_orders() {
    for blue in Faction::ALL {
        for red in Faction::ALL {
            let pair = [blue, red];
            play_to_completion(Pair::matchup(Map::basin(), pair, pair));
        }
    }
}

#[test]
fn independent_generators_agree_through_the_terminal_batch() {
    let pair = [Faction::Survivors, Faction::Mutants];
    play_to_completion(Pair::on_maps(
        Map::arena(42),
        Map::arena(42),
        42,
        pair,
        pair,
    ));
}

/// Drive both sockets through production, movement and the final hash.
fn play_to_completion(mut p: Pair) {
    p.host.ready();
    p.guest.ready();
    while !p.blue.finished() {
        p.advance();
        for (session, game) in [(&mut p.host, &p.blue), (&mut p.guest, &p.red)] {
            if let Some(intent) = check::demo_order(game, session.player()) {
                assert!(session.queue(&[intent]));
            }
        }
    }
    p.until(|p| p.host.report.complete && p.guest.report.complete);
    assert_eq!(p.host.report.rejected, 0);
    assert_eq!(p.blue.completed_recording(), p.red.completed_recording());
    let mut replay = Replay::parse(&p.blue.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(replay.state_hash(), p.blue.state_hash());
    assert!(replay.world().skirmish().unwrap().result.is_some());
}

#[test]
fn formation_steps_use_the_assigned_network_seat() {
    let mut p = Pair::running();
    assert!(p.guest.queue(&[Intent::March {
        unit: 2,
        to: Tile(14, 12)
    }]));
    for _ in 0..5 {
        p.advance();
    }
    assert_eq!(p.blue.world().tile(2), Some((14, 12)));
    assert_eq!(p.blue.state_hash(), p.red.state_hash());
    assert_eq!(p.blue.completed_recording(), p.red.completed_recording());
}

#[test]
fn remote_sites_and_tanker_positions_match() {
    let mut p = Pair::running();
    assert!(p.guest.queue(&[Intent::Action(Action::Place(
        Product::Converter,
        Tile(19, 16)
    ))]));
    for _ in 0..40 {
        p.advance();
    }
    let b = p.blue.world().skirmish().unwrap();
    assert_eq!(b.foundation(1, Product::Converter), Some((Tile(19, 16), 2)));
    assert!(b.sides[1].delivered > 0);

    // Mirror the expanded production demo from the guest seat. Leave room
    // for the input delay and for the relocated converter to fund each job.
    for (order, ticks) in [
        (Action::Purchase(Product::Factory), 25),
        (Action::Place(Product::Turbine, Tile(16, 14)), 30),
        (Action::Place(Product::Depot, Tile(20, 9)), 30),
        (Action::Purchase(Product::SysTech), 35),
        (Action::Purchase(Product::Reaper), 25),
    ] {
        assert!(p.guest.queue(&[Intent::Action(order)]));
        for _ in 0..ticks {
            p.advance();
        }
    }
    assert_eq!(
        p.blue.world().unit_kind(3),
        Some(cco_core::UnitKind::SysTech)
    );
    assert_eq!(
        p.blue.world().unit_kind(4),
        Some(cco_core::UnitKind::Reaper)
    );
    assert_eq!(p.blue.completed_recording(), p.red.completed_recording());
    assert_eq!(p.blue.state_hash(), p.red.state_hash());
}

#[test]
fn guest_queues_and_cancels_confirmed_waypoints() {
    let mut p = Pair::running();
    // The ready handshake may already have sealed the tick-zero batch.
    p.advance();
    assert!(p.guest.queue(&[
        Intent::Waypoint {
            unit: 2,
            to: Tile(13, 12)
        },
        Intent::Waypoint {
            unit: 2,
            to: Tile(13, 10)
        }
    ]));
    p.advance();
    assert_eq!(p.blue.world().waypoints(1, 2).count(), 2);
    assert!(p.guest.queue(&[Intent::Stop { unit: 2 }]));
    p.advance();
    assert_eq!(p.blue.world().waypoints(1, 2).count(), 0);
    assert_eq!(p.red.state_hash(), p.blue.state_hash());
    assert_eq!(p.red.completed_recording(), p.blue.completed_recording());
}

/// The guest issues every order, including a request while still airborne.
#[test]
fn guest_airlift_survives_lockstep_and_playback() {
    let mut pair = Pair::running();
    pair.advance();
    for (action, ticks) in [
        (Action::Purchase(Product::Converter), 15),
        (Action::Purchase(Product::Factory), 20),
        (Action::Purchase(Product::Glider), 20),
        (
            Action::Board {
                unit: 2,
                carrier: 3,
            },
            7,
        ),
    ] {
        assert!(pair.guest.queue(&[Intent::Action(action)]));
        for _ in 0..ticks {
            pair.advance();
        }
    }
    assert_eq!(pair.blue.world().flight(1, 3).unwrap().used(), 3);
    assert!(pair.guest.queue(&[
        Intent::Waypoint {
            unit: 3,
            to: Tile(15, 6)
        },
        Intent::Waypoint {
            unit: 3,
            to: Tile(9, 6)
        },
        Intent::Action(Action::Unload { carrier: 3 }),
    ]));
    for _ in 0..12 {
        pair.advance();
    }
    assert_eq!(pair.red.world().tile(3), Some((9, 6)));
    assert!(pair.blue.world().tile(2).is_some());
    assert_eq!(pair.red.world().flight(1, 3).unwrap().used(), 0);
    assert_eq!(pair.red.state_hash(), pair.blue.state_hash());
    let mut playback = Replay::parse(&pair.blue.completed_recording().unwrap()).unwrap();
    while playback.step().is_some() {}
    assert_eq!(playback.state_hash(), pair.red.state_hash());
}

#[test]
fn commands_follow_the_negotiated_rectangle() {
    let map = Map::rectangle(4, 72, 16).unwrap();
    let mut p = Pair::on_maps(map.clone(), map, 9, MIRROR, MIRROR);
    p.host.ready();
    p.guest.ready();
    p.until(|p| p.host.state == State::Running && p.guest.state == State::Running);
    p.advance();
    assert!(!p.guest.queue(&[Intent::Move {
        unit: 2,
        to: Tile(6, 16)
    }]));
    assert!(!p.guest.queue(&[Intent::Action(Action::Place(
        Product::Converter,
        Tile(72, 0)
    ))]));
    assert!(p.guest.queue(&[Intent::March {
        unit: 2,
        to: Tile(50, 5)
    }]));
    for _ in 0..3 {
        p.advance();
    }
    assert_eq!(p.blue.world().waypoints(1, 2).next(), Some(Tile(50, 5)));
    assert_eq!(p.blue.state_hash(), p.red.state_hash());
}

#[test]
fn imported_layout_and_resolved_document_can_join_each_other() {
    use cco_core::landscape::{Landscape, Surface};
    let mut source = Landscape::new(40, 28, vec![vec![Surface::Open; 40]; 28], vec![]).unwrap();
    for y in 0..28 {
        if y != 14 {
            source.paint(Tile(21, y), Surface::DeepWater).unwrap();
        }
    }
    let blue = source.skirmish().unwrap();
    let red = Map::parse(&blue.document()).unwrap();
    let mut p = Pair::on_maps(blue, red, 9, MIRROR, MIRROR);
    p.host.ready();
    p.guest.ready();
    p.until(|p| p.host.state == State::Running && p.guest.state == State::Running);
    p.advance();
    assert!(
        p.guest
            .queue(&[Intent::Action(Action::Purchase(Product::Converter))])
    );
    for _ in 0..40 {
        p.advance();
    }
    assert!(p.blue.world().skirmish().unwrap().sides[1].delivered > 0);
    assert_eq!(p.blue.state_hash(), p.red.state_hash());
}

#[test]
fn remote_lab_research_is_local_to_the_guest() {
    use cco_core::Upgrade::Refining;
    let mut p = Pair::running();
    for (action, ticks) in [
        (Action::Purchase(Product::Converter), 20),
        (Action::Place(Product::Lab, Tile(19, 16)), 21),
        (Action::Purchase(Product::Research(Refining)), 26),
    ] {
        assert!(p.guest.queue(&[Intent::Action(action)]));
        for _ in 0..ticks {
            p.advance();
        }
    }
    let [blue, red] = &p.blue.world().skirmish().unwrap().sides;
    assert!(!blue.upgraded(Refining) && red.upgraded(Refining));
    assert_eq!(p.blue.state_hash(), p.red.state_hash());
    assert_eq!(p.blue.completed_recording(), p.red.completed_recording());
}

#[test]
fn repeated_defense_orders_round_trip_on_both_peers() {
    let mut p = Pair::running();
    assert!(
        p.guest
            .queue(&[Intent::Action(Action::Purchase(Product::Converter))])
    );
    for _ in 0..20 {
        p.advance();
    }
    let orders =
        [Tile(15, 14), Tile(15, 13)].map(|at| Intent::Action(Action::Place(Product::Wall, at)));
    assert!(p.guest.queue(&orders));
    let mut both_pending = false;
    for _ in 0..15 {
        p.advance();
        let jobs = &p.blue.world().skirmish().unwrap().sides[1].queue;
        assert_eq!(jobs, &p.red.world().skirmish().unwrap().sides[1].queue);
        if jobs.len() == 2 {
            assert_ne!(jobs[0].id, jobs[1].id);
            assert_ne!(jobs[0].building_id, jobs[1].building_id);
            both_pending = true;
        }
    }
    assert!(both_pending);
    assert_eq!(
        p.blue.world().skirmish().unwrap().sides[1]
            .buildings()
            .filter(|b| b.product() == Product::Wall && b.health() == Some(32))
            .count(),
        2
    );
    assert_eq!(p.blue.state_hash(), p.red.state_hash());
    let mut replay = Replay::parse(&p.red.completed_recording().unwrap()).unwrap();
    while replay.step().is_some() {}
    assert_eq!(p.blue.state_hash(), replay.state_hash());
}
