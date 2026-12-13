# CrushConquerAndObliterate Rust

Series 9 rendering prototype. See the [roadmap](RUST_IMPLEMENTATION_PLAN.md)
and [migration baseline](docs/baseline.md). The [M2 headless simulation](docs/simulation.md) runs independently of the renderer.

![Two Series 9 teams with animated aircraft and turbines](docs/series9.png)

## Run

Install stable Rust with Cargo and a native linker. From the repository root run
`cargo run --locked -p cco_game`. Tested with Rust 1.100.1 MSVC and Bevy 0.20.1.
The initial build compiles Bevy. The four GLBs under crates/cco_game/assets
come from the project's Series9 Blender exports. The ground is generated in memory.
No external asset folder, Blender or KKND2 installation is required.

| Input | Action |
| --- | --- |
| WASD | Pan |
| Wheel | Zoom |
| I | Toggle 30° and 35.26° elevation |
| Left click | Select a ground footprint or clear selection |
| F12 | Save target/scene.png, replacing the previous capture |

Click under aircraft to select them. Selection currently uses circular ground
areas, so clicking a tall model above its base can miss. The scene tests
presentation only. No orders, economy or AI are active.

## M1 verification

The default 30° elevation gives 2:1 tile diamonds. The [35.26° alternative](docs/isometric.png)
provides more separation in depth. Both views show the smooth and faceted
aircraft, animated rotors facing the camera, team-specific paint and shadows.
The camera test projects and recovers a known tile at both angles and three scales.

Set the environment variable CCO_SMOKE to 1 for an automated 300-frame run.
Inspect target/scene.png and the log. Expect eight painted instances, six with
animation active. The Windows debug run averaged 26.98 ms per frame over the
last 150 frames at 2880 × 1620 on an RTX 4060 Laptop GPU using Vulkan.
This includes screenshot work. Repeat in release mode for performance decisions.
A separate machine without the legacy installation remains to be tested.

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
