//! Behavioral checks independent of the snapshot representation.
use cco_core::{Event, Replay};
use serde_json::{Value, json};

const MOVEMENT: &str = include_str!("../../../fixtures/movement.json");
const CONSTRUCTION: &str = include_str!("../../../fixtures/construction.json");
const COLLECTION: &str = include_str!("../../../fixtures/collection.json");
const COMBAT: &str = include_str!("../../../fixtures/combat.json");
const VISIBILITY: &str = include_str!("../../../fixtures/visibility.json");

/// Load a known-good fixture.
fn run(text: &str) -> Replay {
    Replay::parse(text.as_bytes()).unwrap()
}

#[test]
fn movement_takes_three_steps() {
    let mut r = run(MOVEMENT);
    for x in 2..=4 {
        assert_eq!(r.step(), Some(vec![]));
        assert_eq!(r.world().tile(1), Some((x, 1)));
    }
    assert_eq!(r.step(), None);
    assert_eq!(r.world().tick(), 3);
}

#[test]
fn construction_charges_only_the_first_placement() {
    let mut r = run(CONSTRUCTION);
    assert_eq!(
        r.step(),
        Some(vec![Event::Rejected {
            player: 0,
            sequence: 1
        }])
    );
    assert_eq!(r.world().construction(), (60, 1));
}

#[test]
fn tanker_conserves_resources() {
    let mut r = run(COLLECTION);
    assert_eq!(r.world().resources(), (14, 0, 0));
    assert_eq!(r.step(), Some(vec![]));
    assert_eq!(r.world().resources(), (4, 10, 0));
    assert_eq!(r.step(), Some(vec![]));
    assert_eq!(r.world().resources(), (4, 0, 10));
}

#[test]
fn exactly_one_destruction_even_with_a_redundant_hit() {
    let mut data: Value = serde_json::from_str(COMBAT).unwrap();
    data["commands"]
        .as_array_mut()
        .unwrap()
        .push(json!({"player":0,"tick":2,"sequence":3,"order":{"hit":{"target":1}}}));
    let mut r = run(&data.to_string());
    for hp in [6, 2] {
        assert_eq!(r.step(), Some(vec![]));
        assert_eq!(r.world().health(1), Some(hp));
    }
    assert_eq!(
        r.step(),
        Some(vec![
            Event::Destroyed(1),
            Event::Rejected {
                player: 0,
                sequence: 3
            }
        ])
    );
    assert_eq!(r.world().health(1), None);
}

#[test]
fn sight_includes_boundary_and_excludes_distant_enemy() {
    let mut r = run(VISIBILITY);
    assert!(r.world().visible(1, 2));
    assert_eq!(r.step(), Some(vec![]));
    assert!(!r.world().visible(1, 2));
}

#[test]
fn sorted_commands_reject_bad_targets_and_wrong_owners() {
    let mut data: Value = serde_json::from_str(MOVEMENT).unwrap();
    data["commands"] = json!([
        {"player":1,"tick":0,"sequence":0,"order":{"move":{"unit":1,"to":[1,2]}}},
        {"player":0,"tick":0,"sequence":3,"order":{"move":{"unit":1,"to":[12,2]}}},
        {"player":0,"tick":0,"sequence":2,"order":{"move":{"unit":1,"to":[1,2]}}},
        {"player":0,"tick":0,"sequence":1,"order":{"move":{"unit":1,"to":[2,1]}}}
    ]);
    let mut r = run(&data.to_string());
    data["commands"].as_array_mut().unwrap().reverse();
    let mut other = run(&data.to_string());
    assert_eq!(r.snapshot(), other.snapshot());
    assert_eq!(
        r.step(),
        Some(vec![
            Event::Rejected {
                player: 0,
                sequence: 3
            },
            Event::Rejected {
                player: 1,
                sequence: 0
            }
        ])
    );
    assert_eq!(r.world().tile(1), Some((1, 2)));
    other.step();
    assert_eq!(r.snapshot(), other.snapshot());
}

#[test]
fn malformed_schedules_are_rejected() {
    let original: Value = serde_json::from_str(MOVEMENT).unwrap();
    for (key, value) in [
        ("version", json!(2)),
        ("ticks", json!(0)),
        ("ticks", json!(1000001)),
        (
            "commands",
            json!([original["commands"][0], original["commands"][0]]),
        ),
        (
            "commands",
            json!([{"tick":3,"sequence":0,"player":0,"order":"load"}]),
        ),
        (
            "commands",
            json!([{"tick":0,"sequence":0,"player":2,"order":"load"}]),
        ),
        ("unknown", json!(true)),
    ] {
        let mut data = original.clone();
        data[key] = value;
        assert!(Replay::parse(data.to_string().as_bytes()).is_err());
    }
}

#[test]
fn bad_checkpoints_leave_the_running_state_unchanged() {
    let mut r = run(MOVEMENT);
    r.step();
    let snapshot = r.snapshot();
    let mut bad: Value = serde_json::from_slice(&snapshot).unwrap();
    bad["world"]["tick"] = json!(0);
    let mut input: Value = serde_json::from_str(MOVEMENT).unwrap();
    input["commands"][0]["order"]["move"]["to"] = json!([8, 1]);
    let different = run(&input.to_string());
    for invalid in [
        bad.to_string().into_bytes(),
        different.snapshot(),
        vec![],
        run(COMBAT).snapshot(),
    ] {
        assert!(r.restore(&invalid).is_err());
        assert_eq!(r.snapshot(), snapshot);
    }
    input["seed"] = json!(10);
    assert_ne!(different.state_hash(), run(&input.to_string()).state_hash());
}

#[test]
fn version_one_hashes_and_all_resume_points() {
    for (text, hashes) in [
        (
            MOVEMENT,
            [0x65226fb24aeafa56, 0xefe93b3f0ecfcaef, 0x2e71936fd7e54c1c],
        ),
        (
            CONSTRUCTION,
            [0x3bc8a0fc18336185, 0x04a1d6aa5c8652f7, 0xf265584ae25545a2],
        ),
        (
            COLLECTION,
            [0x6aeb6b82f3717003, 0x33c58ba2d93e7833, 0xff5b6d6f6dc20df6],
        ),
        (
            COMBAT,
            [0x7be66b1ce5f6caab, 0xe593258444202769, 0xfe4f31d7e7fb4819],
        ),
        (
            VISIBILITY,
            [0xb0a78c262201d582, 0x219a7958fdff9794, 0x4338e41052435ac8],
        ),
    ] {
        let mut reference = run(text);
        let mut checkpoints = vec![reference.snapshot()];
        for hash in hashes {
            reference.step().unwrap();
            assert_eq!(reference.state_hash(), hash);
            checkpoints.push(reference.snapshot());
        }
        for (start, checkpoint) in checkpoints.iter().enumerate() {
            let mut resumed = run(text);
            resumed.restore(checkpoint).unwrap();
            assert_eq!(resumed.snapshot(), *checkpoint);
            for &hash in &hashes[start..] {
                resumed.step().unwrap();
                assert_eq!(resumed.state_hash(), hash);
            }
            assert_eq!(resumed.step(), None);
            assert_eq!(resumed.snapshot(), reference.snapshot());
        }
    }
}
