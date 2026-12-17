# M2 simulation contract

The headless runner executes the five independent [baseline scenarios](baseline.md).
Use a fresh destination filename for each checkpoint. The runner refuses to
overwrite files. Run these commands from the workspace root.

~~~powershell
cargo run --locked -p cco_headless -- fixtures/movement.json
cargo run --locked -p cco_headless -- fixtures/movement.json --save-at 1 target/step1.json
cargo run --locked -p cco_headless --release -- fixtures/movement.json --resume target/step1.json
~~~

Each output row contains the completed tick count, a 16-digit hexadecimal state
hash and a diagnostic event list. The event text is for humans. Only the JSON
documents and hash encoding have a versioned contract. The first run prints

~~~text
1 65226fb24aeafa56 []
2 efe93b3f0ecfcaef []
3 2e71936fd7e54c1c []
~~~

The second run stops after the first row. The third prints the last two rows.
A save at zero captures the starting state. A save at the duration is terminal.

## Input and execution

See [movement.json](../fixtures/movement.json) for a complete recording.
Version 1 accepts a u64 seed, a scenario name, 1 to 1,000,000 ticks and an
array of orders. The CLI accepts documents up to 16 MiB. The seed belongs to
state and is reserved for future systems. These fixtures use no randomness.
Any future random stream must specify its algorithm and checkpoint its state.

1. Parse the entire schedule. Reject unknown fields, players outside 0 and 1,
   commands outside the duration and duplicate (tick, player, sequence) keys.
2. Start at tick index zero. One call to Replay::step advances one logical
   tick regardless of host timing. Empty batches advance movement too.
3. Apply commands in ascending player ID and sequence order, as in the C#
   LockstepGameState. Check current preconditions before each command, as in
   GameCommandExecutor. Reject illegal orders individually and emit Rejected.
   The last valid move for a unit in the batch determines its destination.
4. Advance units in creation order. IDs start at one and are never reused.
   Removal preserves relative order. The baseline construction scenario records
   occupied squares in placement order. Battles assign stable building IDs.
5. Increment the completed tick count. Return events to the caller. The state
   contains no frame times, rendering data or transient events.

## Ground positions in new games

Replay and checkpoint v4 bind ruleset 3. Mapped games store a signed
32.32 position, with a crossing from the last reached cell to a reserved
neighbor and an optional destination quadrant. The midpoint is exact
in eighths of a tile. The renderer receives those offsets on visible
contacts. Navigation restore validates both endpoints and the midpoint.
Battle restore replays the commands. Older recordings retain single-tick
movement and omit the extra fields from their serialized state.

## Numeric rules and scope of the baseline fixtures

Like Fixed64 and FixedVector2, positions use two signed 32.32 components.
The unit is one tile. Conversion floors by arithmetic right shift. Inputs
must be whole tiles on a 12 by 12 map. Restore validates raw coordinates,
including the low bits. One step adds or subtracts exactly one tile on X,
then on Y once X matches. The coordinate bounds keep all intermediate
differences within i64. Damage saturates at zero. Budget checks precede
debits, resource transfers conserve 14 units, and the duration bounds ticks.
No operation depends on build-specific overflow behavior.

The [fixture files](../fixtures) exercise independent rules. Only player zero
builds and operates the tanker. The deposit is at (1,1) and the depot is at
(2,1). The combat fixture accepts a synthetic hit on an opposing target.
Visibility is an inclusive radius query. Pathfinding, collision resolution,
persistent visibility, authored balance and live client integration belong
to later milestones. These are independent domain expectations, not C# traces.

## Encoding and verification

State hashes use compact UTF-8 JSON for the pair [version, world], with
struct fields serialized in declaration order. The representation uses
integers, fixed enum spellings and ordered arrays. SHA-256 is truncated to
the first eight bytes interpreted as little endian, following GameStateHasher.
Rust uses its own schema. Changes to field order or semantics require a
version review and an explanation for changed regression values.

A checkpoint contains the version, SHA-256 of the entire sorted input, the
full SHA-256 of [version, input digest, world] and the world itself. Even
future commands must match. Restore checks both digests, identity, tick
range and bounded state before replacing the current world. Checksums detect
accidental changes. They do not authenticate the source of a save.

Run `cargo test --locked -p cco_core` for rule checks, malformed input,
all 15 reference hashes and all 20 checkpoint boundaries. On Windows,
`./scripts/check-replays.ps1` compares debug and release processes, resumes
debug saves in release and checks the dependency tree for Bevy and wgpu.
The headless CI job runs separately from graphics builds.

## Typed runtime model

M13 stores each mobile role directly on its unit. Stable, monotonically
increasing unit IDs allow binary search after deaths. Contacts carry the
visible role. Missing IDs return `None`. Internally the core distinguishes
unit IDs, player seats, hit points, tick boundaries and spendable credits.
Existing input, observation and event APIs keep numeric values where needed.

Each side owns its structures. Both automatic pads and explicitly chosen
sites go from absent to under construction to operational. Walls and
towers allow repeated instances. Only the prepaid job stores remaining work.

The compatibility module projects this state into the original JSON field
order. It derives legacy role lists, flags and explicit sites when computing
hashes and saving. Match restore rebuilds the state from the bounded replay
prefix, compares the full projection and validates the checksum before
replacing the running world. Use `Replay::restore` for saves. The M12
Series 9 checkpoint at tick 160 is a byte-for-byte regression case.

The local M13 comparison used commit `426a815` as a reference. All twelve
recordings produced identical tick traces and checkpoint bytes. Every
reference checkpoint resumed to the original final state.

## Product definitions and order identity

M27 keeps the stable command vocabulary and shared role properties in
`catalog.rs`. Each faction resolves a product to a `Blueprint` in
`faction.rs`. Its `ProductionKind` identifies the building, mobile unit or
upgrade to create. A mobile blueprint names its factory. Research uses the
lab. `Blueprint::prerequisites()` yields the producer first, then any additional
requirements in declaration order. The first missing prerequisite determines
the reported failure. The client owns models and shortcuts.

M28 assigns a `ProductionOrderId` to each accepted order in execution order.
Both seats share one sequence starting at one. A new foundation gets a
distinctly typed `BuildingId` from its construction order's number. Previews
and rejected commands consume no IDs. Cancellation and destruction never
return IDs to the sequence. A replacement on the same tile has a new ID.

`Job::building_id` refers to the reserved foundation during construction.
Unit and research jobs bind to an operational producer at purchase time.
`Side::building_by_id` resolves either reference. Completing or cancelling
a job uses this exact binding even when other walls of the same kind are
pending. A blocked exit leaves the prepaid job bound to its factory.
The current rules keep factories and labs operational for the rest of play.

IDs are local to a battle. The network exchanges the original commands.
The checkpoint and hash projection still includes only `product` and
`remaining` for each job. Restoring a battle replays the prefix, including
cancelled orders, to recover the same identities and next sequence number.
Tests compare these runtime fields directly in addition to the hashes.

## Production availability

M29 makes `Side::blocked` return `Option<ProductionBlockReason>`. Purchasing,
placement and AI planning query the same rule. Faction restrictions come
first, followed by completed or queued research, duplicate sites, the first
missing prerequisite, queue capacity and credits. A missing prerequisite
carries the exact product, including the upgrade for a research dependency.

Placement keeps its independent seat and footprint checks. It wraps a failed
production check in `PlacementError::Unavailable`. The client translates that
reason in `command/feedback.rs` for both the panel and the placement cursor.
The recorded rejection event retains its original player and sequence.

## Player orders

M30 routes live client input through `Match::submit` in `cco_game/src/orders.rs`.
The panel and battlefield controls pass actions, resolved formation slots or
selected unit IDs. Setup, paused games, results and playback reject orders.
The offline adapter uses the existing blue-seat replay methods. The network
adapter offers the whole group to the assigned session in selection order.
A refused boarding request still consumes its click, and a refused placement
keeps the preview open. The core validates gameplay rules at execution time.

The client test `local_and_loopback_batches_match_and_overflow_is_atomic`
leaves one slot free, rejects a two-unit group and fills the last slot with
an assault. Both peers must match the offline command bytes and state hash.

## Replay and checkpoint modules

M31 keeps the public `Replay` methods and the JSON field order in place.
The implementation separates three responsibilities.

- [Input](../crates/cco_core/src/replay/input.rs) checks versions, duration
  and scenario settings. Live games and parsed recordings use the same
  tick-zero initialization. Rewind keeps the complete command stream.
- [Commands](../crates/cco_core/src/replay/commands.rs) validates and sorts
  the schedule, inserts new orders after the same player's existing orders
  for that tick and selects the contiguous slice for each step.
- [Checkpoints](../crates/cco_core/src/replay/checkpoint.rs) handles hashes,
  snapshots and offline controller recovery. To restore a battle it builds a
  temporary world and steps through the already validated input. This avoids
  serializing, parsing and sorting a second copy of the recording. Only a
  verified world replaces the running one.

The same step function enforces terminal outcomes and the scheduled horizon
for both normal execution and reconstruction. The 1,800-tick battle limit
is shared by victory checks, input validation and offline resume.

## Module boundaries

- `world/skirmish.rs` controls the order of the tick. Its short-lived
  `BattleTick` view borrows the active match, units and field together.
  Economy, production, combat, repairs and victory checks each have a module.
- A placement preview returns a typed `PlacementError`. Input can distinguish
  an invalid footprint from a temporarily unavailable product. The core
  repeats the checks when applying a confirmed order.
- In the game crate, `command/rows.rs` builds the panel, `command.rs`
  dispatches intents and `controls.rs` handles formation keys independently
  of pointer position. `models.rs` owns the GLB scene lifecycle. A missing
  optional role returns `None`. The client logs a mismatched model and skips
  its visual. The asset manifest is still checked at startup.
- `cco_network/src/protocol.rs` defines packets and validates their shape.
  The session controls timing and ownership. No wire fields changed in M14.
