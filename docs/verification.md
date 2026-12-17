# M7 release checklist and evidence

**Local candidate passed on 2026-12-13. Independent Windows acceptance is open.**
The tested host was the M0 development laptop. Windows Sandbox and a separate
clean Windows installation were unavailable. Clearing a child process environment
does not remove installed software, shared libraries or user settings.

## M29 through M31

At M31 the workspace passed 150 tests. The release suite for the five
headless crates passed 110. Formatting, Clippy with warnings denied and
Rustdoc including private items passed.

- M29 tests cover each production block reason and precedence when several
  rules fail. The client checks consistent messages on the panel and cursor.
- M30 sends the same orders to an offline game and a loopback pair. A group
  that exceeds the remaining capacity is rejected in full. The last legal
  order still fits. The three recordings and state hashes agree.
- M31 tests cover versions 1 through 4, conversion to live input, rewind,
  insertion before existing future commands and failed restore. Existing
  tests cover invalid schedules, AI save recovery, viewer seeks and peer hashes.

The M26 comparison described below was repeated after M31. All 4,108 ticks
and 22 checkpoint files matched. The reference saves resumed correctly.
`./scripts/check-replays.ps1` also passed across debug and release builds.

The graphical debug client ran the built-in acceptance scenario. It loaded
the quick save at tick 70, then recorded a blue victory at tick 195. Playback
stepped back from tick 100 to 99 and resumed at double speed. All 196 viewer
trace lines matched the corresponding headless ticks, including the repeated
tick. Live play, replay and the release headless runner ended at hash
`386c8c4d06969f1f`.

## M27 and M28

The local comparison used commit `a589b19` as the M26 reference. The release
headless runner recorded all 22 fixtures before the changes and saved one
checkpoint near the midpoint of each recording. The new runner reproduced
all 4,108 ticks, including hashes, events and final summaries. All 22 new
checkpoints matched the old bytes. Resuming each M26 checkpoint reproduced
the rest of its trace. The Bevy client also matched the M26 traces for
all 215 defense ticks and 220 industry ticks. Captures at ticks 186 and
216 respectively showed the walls, towers, factories and deployed units.
The separate `./scripts/check-replays.ps1` check
also passed for all fixtures across debug and release builds.

The workspace passed 143 tests and the release headless suite passed 106.
Formatting, Clippy and Rustdoc with private items passed. Use
`cargo test --locked -p cco_core --test production` for the faction catalog,
producer binding, rejected orders and rebuilding on a cancelled tile after
restore. A core unit test reverses the order of pending wall foundations to
exercise cancellation and completion by identity. The network test
`repeated_defense_orders_round_trip_on_both_peers` compares the actual
job and building IDs while two walls are pending.

## M24 through M26

The package verifier runs the industry and defenses demonstrations graphically
and the research scenario headlessly. Use `./scripts/check-replays.ps1` for
independent debug and release comparisons with checkpoint recovery.

| Recording | Tick | State hash | Additional coverage |
| --- | ---: | --- | --- |
| industry | 220 | `6e7b5ba03418c5ef` | Macro factory in progress at tick 85, separate factory exits |
| research | 210 | `50551f0a7a748a6d` | Lab research active at tick 67, oil transfer and unit timings |
| defenses | 215 | `d72f62c6bebfe65f` | Partly damaged wall at tick 195, two towers and four independent wall segments |

Core tests compare a resumed game with uninterrupted play and check the
last simultaneous pulse of a destroyed tower. Loopback tests send research
orders and repeated wall placements from the guest. The standard AI league
still uses the original roster. Automated base planning and balance tuning
are separate work.

## M23

Run `cargo test --locked -p cco_game review::` to compare replay seeks
against linear state hashes on crossing, network, airlift and v4 ford.
Coverage includes the beginning, terminal state, one tick before the end,
rate boundaries, pointer geometry and returning to setup. The portable
test pauses the recorded acceptance match at tick 100, goes back one tick,
selects double speed and compares the final hash with the original match
and headless playback.

## M22

The graphical check saves the Basin match at tick 70, pauses at 75,
loads tick 70 and resumes to a blue victory at 195 (`386c8c4d06969f1f`).
Smoke mode uses `target/acceptance-quick.json`. Tests restore scripted,
seeded and rectangular games in independent clients, compare 120
subsequent tick hashes and the command stream, simulate a failed write
and reject a modified checksum without replacing the active game.

## M21

The [terrain tests](terrain.md#rendering-and-verification) compare
incremental rendering with a full repaint, hide undiscovered shoreline
information and exercise transparent, opaque, oversized, nonsquare and
invalid images. The [ford capture](terrain.png) uses generated materials.
The portable test exercises a native live match, legacy replays and a
newly prepared ford. The latter must match the M20 hash at tick 365.

## M20

New recordings use two ticks per ground step. Travel, boarding and the
timing of first contact change the results of scripted battles. Keep
the fifteen earlier fixtures as regression inputs. The four `v4-*.json`
recordings exercise the current rules.

| Recording | Tick | State hash |
| --- | ---: | --- |
| network | 195 | `1798b2b7da4f221d` |
| relay | 270 | `7919d86f790be614` |
| arena42 | 450 | `ad39514318e16940` |
| ford | 365 | `59072b9a75567785` |

Run `./scripts/check-layouts.ps1` to repeat the offline layout sweep.
All 66 maps passed. Four duels reached the 1,800 tick limit under the
new movement rules (`mute_06`, `robo_05`, `robo_12` and `robo_14`).
The limit and the victory rules remain unchanged.

## M18 and M19

The [rectangle example](arenas.md#rectangular-battlefields) matched the
headless result in the graphical client. Run `./scripts/check-layouts.ps1`
against the offline JSON documents. It verifies independent deployment,
both economies, identical embedded maps and unchanged source files.

On all 51 single-player and 15 multiplayer layouts, Neon versus Argon
at normal difficulty and seed 42 ended by HQ destruction between ticks
290 and 1,550. Each side delivered at least 520 oil. Eighteen layouts
needed no additional wells, 22 needed one and 26 needed two. These checks
establish basic playability. They do not measure matchup balance.

The graphical replay of mlti_01 matched the tick 375 hash
`36d6a786ecc166fb`. A separate two-client loopback run used the converted
layout on the host and a prepared map on the guest. The reports agreed on
301 boundaries and the recordings were byte-identical. The portable check
uses the synthetic 36 by 20 ford and reproduces `0703d18130e0fd9a` at tick
315. No converted game map is included in the repository or release.

## M16 and M17

The portable check plays `fixtures/waypoints.json` through tick 13
(`8097aed3b5eeebf6`) and `fixtures/airlift.json` through tick 100
(`99564423bdf4819f`). It checks that Scout 1 boards glider 3 at tick 58
and disembarks at (13, 16) at tick 75. The graphical run captures the
[glider over water](airlift.png) at tick 72.

Core tests cover the route limit, cancellation, capacity reservations,
blocked exits, carrier loss and restoring a checkpoint mid-flight.
Loopback tests issue waypoint, halt, boarding and unloading orders from
the guest. M17 used protocol 4. M18 introduced protocol 5 for rectangular grids.

## M13 through M15

The M12 tick-160 checkpoint is stored in `crates/cco_core/tests/data`.
The compatibility test checks restoration, byte-identical export and
rejection of modified site data. A local comparison against `426a815`
also covers all twelve full traces and one checkpoint per recording.

Regression cases include the full building lifecycle, typed preview errors,
missing optional visuals and formation shortcuts over the command panel.
The M14 planner reference covers 384 orders across 64 generated maps, two
seats and three formations. See [performance measurements](performance.md).
Run the existing portable verifier to exercise the split Bevy systems in
live, replay, network, editor and advanced production scenarios.

## M10 through M12

- M10 tests exercise compact, line and column destinations, a single-cell
  crossing, collision retries, checkpoint recovery and guest authority.
- M11 covers both seats, illegal sites, cancellation, delivery conservation,
  deployment from a relocated factory and LAN synchronization.
- M12 covers site dependencies, refunds, enhanced production, repair limits,
  specialist removal, saved roles, keyboard controls and GLB contents.
  The workspace has 80 tests. All twelve fixtures are checked for matching
  debug and release traces and cross-profile checkpoint recovery.

The M12 portable build included 36 verified GLBs. The release check plays
`fixtures/series9.json` in the packaged client and captures the four
new roles at tick 170. The expected tick 185 hash is `d6407ed345079ef7`.
See [the reference frame](roster.png).

## M9 additions

The [seeded skirmish](arenas.md) suite checks 514 seeds for rotation
symmetry, deterministic generation, editable map round trips, reachability
and clear sites. All 16 ordered faction pairs produced units, earned income
and damaged at least one headquarters. The menu and radar tests check
rerolling, returning to The Basin and hiding the preview during gameplay.

On seed 42 the graphical Survivors versus Mutants loopback run completed
at tick 185. Both clients agreed on 186 boundaries including tick zero,
rejected zero commands and wrote identical recordings. A separate Neon
versus Argon duel ended at tick 385 with hash `7d4c699418238a72` in
graphical and headless playback. All eleven fixtures matched across debug
and release with checkpoint recovery. The portable check now generates
seed 42, loads the exported map and compares the resulting duel recording
with `fixtures/arena42.json`.

## M8 additions

The M7 observations below describe the original six-model build. M8 includes
24 GLBs including the Survivors and Mutants placeholders, and ten regression fixtures. The package check also runs a mixed
AI duel, compares its recording against fixtures/relay.json and checks the
graphical replay hash. See [factions](factions.md).

## Reproduce the build

Use the stable x86_64-pc-windows-msvc toolchain, PowerShell 7 and a native linker.
From the repository root run the development checks in README.md, then run

~~~powershell
./scripts/check-replays.ps1
./scripts/package.ps1
~~~

The package script builds both executables using Cargo.lock, checks each
staged GLB against the source-controlled manifest and prints a ZIP path.
It creates a new timestamped directory inside target/dist. The ZIP is a local
artifact. No upload or publication is part of the build. The ZIP digest sits
beside it. SHA256SUMS covers the extracted files except the checksum list
itself. The executable additionally checks each required GLB against the
compiled manifest before Bevy starts.

## Independent acceptance procedure

1. Use a fresh Windows x86-64 machine with a supported graphics driver, without
   KKND2, Blender, .NET development tools, C# game files, Cargo or model paths.
   Copy only the ZIP and its checksum sidecar.
2. Check the SHA-256, extract to a new folder and run `.\verify-release.ps1`
   in the extracted folder. The script runs directly against the two EXEs.
3. Inspect the printed evidence directory. Confirm the four screenshots show
   actual models, correct team colors and visible terrain. Open the game once
   without smoke mode and check selection, pan, zoom and saving with F9.
4. Record Windows build, graphics device, driver, package digest, observed
   hashes and the outcome. Keep this gate open until a separate run passes.

## Local observations

The archive was extracted under a fresh temporary path containing spaces.
The verifier checked SHA256SUMS. Each process used another fresh working
directory, a small allowlist of Windows variables and a PATH containing only
System32 and Windows. No Cargo or Bevy asset-root environment was inherited.
The game resolved its six GLBs beside the executable.

| Check | Local evidence |
| --- | --- |
| Live skirmish | Enter and production shortcuts went through the normal command panel on an accelerated fixed clock. Blue won on tick 185. |
| Recorded game | Graphical and headless playback both reproduced the live hash `98518c057e55f0d4`. |
| Two players | Host and guest completed the loopback match. Both confirmed 181 boundaries. Their recordings matched fixtures/network.json byte for byte. |
| Regression | Debug and release traces and cross-profile checkpoint recovery matched for all nine fixtures. |
| Performance | [CPU and GPU measurements](performance.md) cover the M0 hardware and provisional stress budget. |
| Portable content | [Asset and notice inventory](assets.md) includes six verified exports and 400 Windows dependency records. 23 packages had no detected top-level or explicitly declared notice file. Review before redistribution. |

## M0 scope review

| Requirement | Implementation and limits |
| --- | --- |
| Isometric display, selection, movement and visibility | [Skirmish](skirmish.md) and [navigation](navigation.md) cover the Series 9 GLBs, two camera angles, fog, radar, group orders and tile movement. M20 adds fixed-point subcell movement. |
| Construction, harvesting, combat and scripted AI | The Basin supports a complete mirror match. Manual placement, turbine bonuses and repairs are available. Bots use the original sites and products. |
| Lockstep, recording and review | [Network guide](multiplayer.md) covers two trusted peers. The headless inspector and checkpoints support review. No C# recording import, reconnect or public matchmaking. |
| Random maps and headless matches | Seeded skirmishes support AI, multiplayer and map export. The original 24 by 24 maps have mirrored starts. M18 also supports rectangular battlefields. The navigation generator remains available. |
| AI, training and editor | [AI tools](ai.md) and [map editor](editor.md) are available. M16 adds queued movement. M17 adds transport. Full AI behavior parity remains deferred. |
| Independent assets | Procedural terrain, Bevy font, generated cues and local Series 9 exports. No installation discovery, sprite conversion or legacy readers. Final sound, music, art, further factions and balance tables are outstanding. |
