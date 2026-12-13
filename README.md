# CrushConquerAndObliterate Rust

Playable skirmishes with Series 9, Survivors, Mutants and the Relay test faction. Start with the [Basin guide](docs/skirmish.md). See the [roadmap](RUST_IMPLEMENTATION_PLAN.md),
[migration baseline](docs/baseline.md), [simulation contract](docs/simulation.md)
and [map format and navigation rules](docs/navigation.md).

![Series 9 base with turbine, maintenance depot, SysTech and Reaper](docs/roster.png)

The [terrain guide](docs/terrain.md) shows how to install optional original
PNGs. Try the ford with `cargo run --locked -- fixtures/v4-ford.json`.
New matches use two ticks per ground step. A compact group of SysTechs
can share up to four positions on one tile.

Use **Tab** to reach [Industry](docs/skirmish.md#industry). Place a lab
with **J** and a macro factory with **K**. **N**, **V** and **Y** train
the Seeder, Bulwark and Radiator. Try `fixtures/industry.json`.

[Lab research](docs/skirmish.md#lab-research) uses **R** for refining,
**E** for automation and **O** for the depot overhaul during a match.

[Base defense](docs/skirmish.md#base-defense) adds **Z** for walls,
**T** for arc towers and **G** for solar towers. Hover over your towers
to inspect coverage. Try `cargo run --locked -- fixtures/defenses.json`.

During a match, press **F** to cycle formations and **P** to choose sites
for the converter and factory. **Tab** shows [advanced production](docs/skirmish.md#advanced-orders).
Place a turbine or depot with **5** or **6**. Train a Reaper or SysTech
with **7** or **8**. Try the demonstration with
`cargo run --locked -- fixtures/series9.json`.
For a [river crossing by glider](docs/skirmish.md#air-transport), run
`cargo run --locked -- fixtures/airlift.json`.

For the simulation structure and reproducible performance checks see
[the typed runtime model](docs/simulation.md#typed-runtime-model) and
[group navigation measurements](docs/performance.md#m15-group-navigation).

## Random skirmishes

Press **R** in setup to generate a battlefield and preview it on the minimap.
Press **Enter** to play or **T** to return to The Basin. To reproduce a map,
use its displayed seed. See [seeded skirmishes](docs/arenas.md) for export,
editing, multiplayer and AI matches.

~~~powershell
cargo run --locked -- --random 42
cargo run --locked -- --factions survivors mutants --random 42
cargo run --locked -- fixtures/arena42.json
~~~

## Faction selection

Use **F** for blue and **G** for red in setup. Survivors and Mutants currently
use separate copies of the Series 9 models. All three build 1 then 2.
Relay (test) builds 2 then 1. See the [faction guide](docs/factions.md)
for production rules, the model catalog and LAN setup.

~~~powershell
cargo run --locked -- --factions survivors mutants
cargo run --locked -- fixtures/relay.json
~~~

## Portable Windows build

See [setup and controls](docs/release.md), the [M7 release checks](docs/verification.md),
[performance results](docs/performance.md) and [content inventory](docs/assets.md).
For a local test build use PowerShell 7 from the repository root.

~~~powershell
./scripts/package.ps1
~~~

Extract the resulting ZIP under `target/dist`. In the extracted directory
open `cco_game.exe` or run `.\verify-release.ps1` for the acceptance sequence.

## Two-player multiplayer

Start the host and guest in separate terminals, then press Enter in both
windows. The host plays blue and the guest plays red.

~~~powershell
cargo run --locked -- --host 127.0.0.1:47690
cargo run --locked -- --join 127.0.0.1:47690
~~~

See [multiplayer and replay verification](docs/multiplayer.md) for trusted LAN
play, custom maps, automatic recordings and the latency check.

## Import terrain layouts

Use the [offline map importer](docs/map-import.md) to convert local LPS and
LPM files into rectangular terrain documents. The editor shows terrain,
movement access, oil and explicit start locations using temporary colors.
In skirmish setup press **C** to choose a local map. Use Page Up or Page Down
to browse, then click a row or press **1–8**. Check the preview and press
**Enter**. Both single-player and multiplayer layouts support two-seat
skirmishes. See [scenario rules](docs/map-import.md#play-a-skirmish).

~~~powershell
cargo run --release --locked -p cco_import -- "../KKND Krossfire/LEVELS" local-maps
cargo run --release --locked -- --editor local-maps/multiplayer/mlti_01.json
cargo run --release --locked -- --arena local-maps/singleplayer/robo_01.json
cargo run --release --locked -- --arena examples/ford.json
~~~

## AI and map editor

Press B in setup to cycle through Script, Neon, Argon, Helium and Xenon.
L selects a difficulty. The original M4 script is the default on The Basin. Random maps use the four AI commanders.
See the [AI and training guide](docs/ai.md) and [editor guide](docs/editor.md).

~~~powershell
cargo run --locked -- --editor basin-edit.json
cargo run --release --locked -p cco_headless -- --tournament 42 1 normal
cargo run --locked -- fixtures/duel.json
~~~

## Run a local skirmish

Install stable Rust with Cargo and a native linker. The project was tested with
Rust 1.100.1 MSVC and Bevy 0.20.1. Run these commands from the workspace root.

~~~powershell
cargo run --locked
cargo run --locked -- fixtures/basin.json
cargo run --locked -p cco_headless -- fixtures/basin.json
~~~

The first command opens the setup screen. Press Enter to play, or H for
half speed. The other commands play a complete example match with or
without graphics. The Series 9 models and procedural terrain are local.

Build the converter with 1. Once it is ready, build the factory with 2.
Press 4 to train strikers as credits arrive. Send a group across the
river with Q and protect your headquarters against the red waves.

| Input | Action |
| --- | --- |
| C in setup | Browse local skirmish maps and converted terrain |
| R / T | Generate a random skirmish / restore The Basin in setup |
| Shift + right click | Append a formation waypoint on the terrain or minimap |
| H during play | Halt the selection and clear its route |
| F during play | Cycle compact, line and column for the next move |
| F / G | Cycle blue / red faction in setup |
| P during play | Toggle automatic or manual placement. Left-click to confirm a green site. |
| 1 / 2 | Build the income / production site |
| 3 / 4 | Produce the light / heavy unit |
| Tab | Switch production pages for Series 9, Survivors and Mutants |
| 5 / 6 | Place a turbine / maintenance depot |
| 7 / 8 / 9 | Train a Reaper / SysTech / transport glider |
| Right click a friendly glider | Board selected ground units |
| U | Unload the selected glider when landed |
| X | Cancel the newest order with a full refund |
| Q | Order all combat units toward the enemy HQ |
| Space | Pause or resume offline |
| M | Toggle synthesized sound in setup or pause |
| Enter on results | Return to setup for a new game |
| Click or drag with the left mouse button | Select a unit or group |
| Shift + click or drag | Toggle a scout or add a group |
| Left click clear ground or right click | Send the selected group to a destination |
| Left / right click minimap | Center the camera / move the selected group |
| WASD / wheel | Pan / zoom |
| I | Toggle 30° and 35.26° elevation |
| Esc | Clear selection |
| F5 / F8 | Save an offline skirmish / load from setup or pause |
| F10 | Watch the last local recording from setup |
| F9 | Save completed ticks to target/last-match.json, replacing the previous recording |
| F12 | Save target/scene.png, replacing the previous capture |

In an offline skirmish, **F5** saves progress. **F8** in setup or pause
loads the game paused. Press **Space** to continue. See
[save and resume](docs/skirmish.md#save-and-resume) for file details.

Open the [replay viewer](docs/review.md) with **F10** from setup. Click the
timeline to seek, use **Left/Right** to step and **Up/Down** to change
speed. **Esc** returns to setup. You can also play saved orders with `cargo run --locked -- target/last-match.json`.
Set CCO_SMOKE to 1 to take an automatic screenshot at frame 150 and close
after at least 300 frames and the end of playback. The original M1
[model preview](docs/series9.png) and [alternate projection](docs/isometric.png)
remain available for comparison.

## Rectangular skirmishes

Generate a [rectangular map](docs/arenas.md#rectangular-battlefields) and start it locally.

~~~powershell
cargo run --locked -p cco_headless -- --generate 42 target/wide.json 72 36
cargo run --locked -- --arena target/wide.json
~~~

## Navigation sandbox

Use `cargo run --locked -- --sandbox` for the M3 crossing, `--seed 123`
for procedural navigation terrain or `--map target/map.json` for a custom map.
These modes retain movement and sight tests without the scripted opponent.

## Headless simulation

Run `cargo run --locked -p cco_headless -- fixtures/movement.json` to print the three tick hashes. See the [simulation contract](docs/simulation.md) for checkpoint and replay commands.

## Development checks

Run these commands from the workspace root.

~~~sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps --document-private-items
~~~
