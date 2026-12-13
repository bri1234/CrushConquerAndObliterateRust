# Two-player matches and replay verification

## Play a match

Run the host first, then the guest in a second terminal at the workspace root.
These addresses keep both processes on the same machine.

~~~powershell
cargo run --locked -- --host 127.0.0.1:47690
cargo run --locked -- --join 127.0.0.1:47690
~~~

For a trusted LAN, use the host's numeric LAN address in both commands.
The host listens on the specified address and accepts one guest. The stream
has no encryption or authentication. Both peers simulate the entire world,
so fog of war is a presentation feature. Use only with a trusted opponent.

Both players use The Basin by default. For a [seeded map](arenas.md),
append the same selector such as `random:42` to both commands.
To use an [edited arena](editor.md),
append the path to the appropriate local map file on each command line.
Both copies must describe the same map, including the order of its spawns.
The clients check both starting positions and required services locally.
Maps and assets are never downloaded from the other player.

For a mixed match, prefix both commands with the same
[`--factions BLUE RED` selection](factions.md). The host commands blue and the guest commands red. Press **Enter** or click
**Ready** in each window. Both players start with normal production speed
and the selected seed. Authored maps use seed 9. Use the [skirmish controls](skirmish.md) for movement and
production. Q targets the opposing headquarters. M toggles local audio.
Pause, half speed, bots and local restarts are disabled during network play.
Close both windows and start fresh processes for a rematch.

## Read the result

On completion or a detected failure, each running client writes a new
`target/net-Host-<milliseconds>` or `target/net-Guest-<milliseconds>` directory.
The window and terminal show its path. A process closed manually may exit
before saving. F9 can save a prefix while playing to `target/last-Host.json`
or `target/last-Guest.json`. F12 captures `target/Host.png` or `target/Guest.png`.
These shortcuts replace the previous file for that role.

- `sync.json` contains the local identity, role, count of simulation rejections,
  tick comparisons, completion flag, first divergent tick and any error.
  Hashes are unsigned 64-bit integers. Use an integer-preserving JSON reader.
- `match.json` contains both command streams and the embedded map after at
  least one completed tick. A stopped match may contain an unconfirmed prefix.
  Check `complete` before treating it as a verified result.

Play any recording from blue's perspective or inspect it without a renderer.
Checkpoint destinations must be new files.

~~~powershell
cargo run --locked -- fixtures/network.json
cargo run --locked -p cco_headless -- fixtures/network.json --save-at 80 target/net-tick80.json
cargo run --release --locked -p cco_headless -- fixtures/network.json --resume target/net-tick80.json
~~~

## Imported terrain

Pass a converted terrain file or its prepared scenario after the address.
Both clients resolve the map independently. A matching map digest includes
the complete grid, markers, assigned camps and wells. Paths may differ.
The lobby still has two seats, even when a layout contains eight markers.

~~~powershell
cargo run --locked -- --host 127.0.0.1:47690 local-maps/multiplayer/mlti_01.json
cargo run --locked -- --join 127.0.0.1:47690 local-maps/multiplayer/mlti_01.json
~~~

## Lockstep protocol

The Rust transport uses TCP with a four-byte big-endian size followed by
1 to 16,384 bytes of JSON. A partial read or write can span multiple renders.
The two clients compare protocol 9, replay and snapshot versions, faction pair, ruleset,
SHA-256 of the reserialized map, seed, five ticks per second and the initial
state hash. Both peers must exchange ready messages after these checks.

After N completed ticks, each peer seals one batch for tick N with the current
state hash and a terminal flag. Even idle players send a batch. Input arriving
after sealing goes into the next batch. Both batches must arrive and agree
on the boundary before either side advances locally. Commands execute in
blue then red order, preserving the order within each batch. Tick zero and
the final empty batches are compared too. A hash or terminal mismatch stops
the session at that boundary and sets `first_divergence`.

| Condition | Handling |
| --- | --- |
| Missing batch | Wait without advancing. Show a waiting message after one second. |
| Disconnect or timeout | Stop without reconnect, rollback or bot substitution. Guest connection allows five seconds. Listening has no deadline. Lobby inactivity allows 120 seconds and protocol or match inactivity allows 15 seconds. |
| Duplicate, late or future tick, unexpected message, bad frame, invalid tile or zero unit ID | Abort with a protocol or decoding error. |
| Too many orders | Refuse a local group atomically above 96 orders per player per batch. Abort for oversized peer batches or more than 120,000 combined orders. |
| Unowned unit or illegal purchase | The core validates orders for the assigned seat. Both simulations record the same rejection. A packet cannot select a player. |

## Compatibility

The [simulation contract](simulation.md) still applies to Rust v1 recordings
and checkpoints. Historical Series 9 mirror network games used v2 and ruleset 1 for both formats with a required
`ruleset` field, a duel map and two normal difficulty settings. Checkpoints
are tied to the full input digest. Restoration checks the schema, ruleset,
checksum and reconstructed state at the saved tick. Future incompatible rule
changes require a new ruleset number even if the JSON layout stays the same.

Replay v3 used ruleset 2. New games use replay and checkpoint v4, ruleset 3 and protocol 9.
Protocol 6 introduced [subcell movement](navigation.md#movement-and-sight).
Protocols 7, 8 and 9 extend the command vocabulary with industry, research
and repeatable defenses. Earlier recordings retain their existing fields
and timing. A recording containing new products requires a compatible build. Both peers validate the same ordered pair before starting.

The C# reference compares periodic hashes in `LockstepMatchController`.
The Rust implementation compares every tick to locate the first mismatch.
Its protocol and recordings are independent. The C# `GameRecordingLib`
analysis directory stores setup, terrain, event and time-series files and
optional snapshots. Those observations cannot uniquely recover both ordered
Rust input streams. Import would need explicit mappings for map coordinates,
entity identities, commands and rules plus reference traces. M6 leaves legacy
import out and has no runtime dependency on the C# project or old game data.

## Reproduce the checks

~~~powershell
cargo run --release --locked -p cco_headless -- --net-check target/latency-run 35
cargo test --locked -p cco_network
./scripts/check-replays.ps1
~~~

The first command requires a new directory. Two independent threads use
loopback TCP. The guest waits 35 ms after every step before its next batch
(default 5 ms, range 0–1000 ms). The checker compares both recordings byte for
byte and replays the match against every boundary. The reference match ends
in a blue victory at tick 195 with 196 comparisons and hash `1798b2b7da4f221d`.
The divergence test injects an extra purchase on blue's simulation only and
checks that both reports stop at tick 3.

For an automated graphical run, set `$env:CCO_SMOKE = 'network'` in both
terminals before the loopback commands. Each client readies automatically,
runs the same orders on an accelerated clock, captures its view at tick 85
and exits after writing the report. Clear the variable in each terminal with
`Remove-Item Env:CCO_SMOKE` before returning to manual play.

Protocol 3 introduced per-unit waypoint and halt commands. Protocol 4 adds
boarding and unloading. Both peers record the
same slots in confirmed tick order. Existing recordings remain playable.
Protocol 5 validates both axes against the agreed map dimensions. Use matching client builds for new sessions.
