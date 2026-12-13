# CrushConquerAndObliterate Rust

Interactive Series 9 navigation prototype. See the [roadmap](RUST_IMPLEMENTATION_PLAN.md),
[migration baseline](docs/baseline.md), [simulation contract](docs/simulation.md)
and [map format and navigation rules](docs/navigation.md).

![The crossing with a blue scout group and the tactical map](docs/crossing.png)

## Run

Install stable Rust with Cargo and a native linker. The project was tested with
Rust 1.100.1 MSVC and Bevy 0.20.1. Run these commands from the workspace root.

~~~powershell
cargo run --locked
cargo run --locked -- --seed 123
cargo run --locked -- fixtures/crossing.json
~~~

The first command opens the hand-built map with four controllable blue scouts.
The second generates a new battlefield. The third plays a 35-tick recording
of the river crossing. Red units are stationary in the example. There is no
combat, economy or AI in this interactive milestone. The game loads the
project's own Series 9 GLBs and generates terrain textures in memory.

| Input | Action |
| --- | --- |
| Click or drag with the left mouse button | Select a scout or group |
| Shift + click or drag | Toggle a scout or add a group |
| Left click clear ground or right click | Send the selected group to a destination |
| Left / right click minimap | Center the camera / move the selected group |
| WASD / wheel | Pan / zoom |
| I | Toggle 30° and 35.26° elevation |
| Esc | Clear selection |
| F9 | Save completed ticks to target/last-match.json, replacing the previous recording |
| F12 | Save target/scene.png, replacing the previous capture |

Replay your saved orders with `cargo run --locked -- target/last-match.json`.
Set CCO_SMOKE to 1 to take an automatic screenshot at frame 150 and close
after at least 300 frames and the end of playback. The original M1
[model preview](docs/series9.png) and [alternate projection](docs/isometric.png)
remain available for comparison.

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
