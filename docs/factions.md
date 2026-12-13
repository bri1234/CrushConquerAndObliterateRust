# Faction guide

Series 9 remains the default. **Survivors** and **Mutants** have separate
IDs and independent asset directories. They currently use copies of the
Series 9 models and the same gameplay values. Their original art and
faction-specific rules remain pending. **Relay (test)** retains the
alternative economy and six other Series 9 models used for integration tests.

## Choose a matchup

In skirmish setup press **F** to cycle blue and **G** to cycle red, or click
the corresponding row. **B** still selects the opposing strategy. **Enter**
starts the match. The rules, visuals and starting resources follow the chosen
faction. Colors, controls and starting locations follow the seat.

~~~powershell
cargo run --locked -- --factions survivors mutants
cargo run --locked -- fixtures/relay.json
cargo run --locked -p cco_headless -- --factions relay series9 --duel neon argon 9 normal target/relay-duel
~~~

Both IDs always appear in blue then red order. Use lowercase `series9`,
`survivors`, `mutants` or `relay`. The client accepts the prefix for local setup, `--random SEED`, `--arena FILE`,
`--host` and `--join`. The headless runner accepts it for `--duel`.
The historical tournament and training commands keep the Series 9 baseline.
Playback reads the recorded pairing. The sample duel requires a new output
directory. The v4 duel ends with blue winning at tick 270 (`7919d86f790be614`). The historical fixture ends with red winning at tick 240 with hash `bc55c0a98df4c0ea`.

For a [network match](multiplayer.md) give the same blue/red pairing in both
terminals. Press Enter in each lobby. Mismatched pairs fail before tick zero.

~~~powershell
cargo run --locked -- --factions relay series9 --host 127.0.0.1:47690
cargo run --locked -- --factions relay series9 --join 127.0.0.1:47690
~~~

## Economy and production

Survivors and Mutants follow the Series 9 column. All factions start with one light unit, a 150-point HQ and 2,400 oil. On the default pad a delivery
cycle takes 20 ticks. Costs and durations below are for normal difficulty.
The queue, cancellation and five-tick-per-second clock follow the
[Basin guide](skirmish.md).

| Rule | Series 9 | Relay (test) |
| --- | --- | --- |
| Starting credits | 240 | 220 |
| Opening keys | 1 then 2 | 2 then 1 |
| Oil per trip | 40 | 32 |
| 1 · Income site | Converter, 80 credits, 15 ticks, 2×2 | Pump, 65 credits, 12 ticks, 1×1, requires Works |
| 2 · Production site | Factory, 100 credits, 20 ticks, 2×2, requires Converter | Works, 80 credits, 18 ticks, 2×2 |
| 3 · Light unit | Scout, 30 credits, 8 ticks, 10 HP, 2 damage | Skimmer, 28 credits, 7 ticks, 12 HP, 2 damage |
| 4 · Heavy unit | Striker, 60 credits, 15 ticks, 24 HP, 5 damage | Crawler, 54 credits, 13 ticks, 22 HP, 5 damage |
| 5 · Turbine | 65 credits, 15 ticks, 1×1, requires Converter | Unavailable |
| 6 · Maintenance depot | 80 credits, 20 ticks, 2×2, requires Factory | Unavailable |
| 7 · Reaper | 95 credits, 22 base ticks, 32 HP, 7 damage, requires Factory and Turbine | Unavailable |
| 8 · SysTech | 45 credits, 13 base ticks, 12 HP, no attack, requires Factory and Depot | Unavailable |
| 9 · Transport glider | 100 credits, 20 base ticks, 28 HP, no attack, 10 places, requires Factory | Unavailable |

See [advanced orders](skirmish.md#advanced-orders) for the production bonus
and automatic repairs. The new balance values are provisional.

For Relay, build the Pump as soon as the Works completes. A Skimmer requires
only the Works. Spending the Pump budget too early can delay income.
A Crawler requires both sites. Relay recovers five credits once per own robot
lost while the Works is online. This credit is separate from delivered oil.
Relay's small Pump frees three cells on the original pad. Map validation
keeps the larger Series 9 pads clear so every accepted arena can host both.

## Replace a placeholder

The local authoring folders `models/Survivors` and `models/Mutants` each
started as a copy of the 96 Blender files and 96 GLBs under `models/Series9`.
These folders are outside the Rust repository. Only the nineteen runtime roles
per faction are staged in the repository. No authoring folder is required to play.

1. Edit the appropriate faction's Blender source and export its GLB.
2. Copy the GLB to `crates/cco_game/assets/survivors/` or
   `crates/cco_game/assets/mutants/`. Keep the current filename or adjust
   the corresponding entry in `crates/cco_game/src/visuals.rs`. Replace
   `with_file` with `model` for a custom scale or animation index.
3. Update the digest and source path in `crates/cco_game/assets.sha256`.
   Use `Get-FileHash -Algorithm SHA256` and lowercase hex. Keep the
   other factions' entries unchanged. Run the tests and rebuild the ZIP.

## Implementation and verification

- The core's `Faction`, `Rules` and `Blueprint` types map stable production
  roles to names, prices, ticks, dependencies, sizes and combat profiles.
  The C# reference maps faction-specific numeric identities in
  `LockstepGameState.StartingForce`. Rust records named factions and role
  commands. The renderer never needs interleaved C# IDs.
- The script and four planners consume the opening sequence. Route analysis
  uses the same reserved cells as movement. Difficulty scales faction prices
  and work durations before purchase and cancellation.
- The game's `visuals.rs` catalog supplies the basic and advanced roles, model paths, scale
  and optional looping clip. Swap an ordinary model by updating that catalog,
  the staged GLB and the SHA-256 manifest. The common loader uses scene zero
  and paints the material named `TeamColor`. New mechanics still require
  explicit deterministic code and a ruleset review.
- Existing Series 9 v1 and v2 hashes stay unchanged. New battles
  use replay and checkpoint v4 with ruleset 3 and a required two-element
  `factions` array. The pairing is bound to the initial state, checkpoint
  input digest and network handshake. Older clients cannot play these matches.
- Automated checks cover 16 ordered pairs over loopback, 64 AI duels rotating
  all four strategies, UI selection, script production, refunds, salvage, pad
  occupancy, malformed input, checkpoint identity, GLB materials and clips.
  The graphical Relay mirror was also inspected in both player colors.
  Reproduce with `cargo test --locked --workspace` and
  `./scripts/check-replays.ps1`. The portable verifier recreates and plays the
  mixed fixture in addition to the Series 9 acceptance run.
