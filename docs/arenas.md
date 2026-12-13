# M9 seeded skirmishes

## Pick a map

In setup press **R** for a new battlefield. The lower-left preview shows the
terrain, both headquarters and the two wells. The number above the controls
is the map seed. Press **R** again to roll another map, **Enter** to start
or **T** to restore The Basin and its scripted opponent. The preview ends
at match start. It never writes to the players' exploration history.

![Setup for seed 42 with both start sites and river crossings on the minimap](arena42.png)

**F** and **G** select factions. **B** cycles through Neon, Argon, Helium
and Xenon. **L** changes difficulty. A new random map keeps the selected bot,
or selects Neon when leaving the scripted scenario. Starting a new match
after the results screen keeps the selected arena.

Use an unsigned 64-bit integer to reproduce a map. These commands start
the same terrain with different faction choices.

~~~powershell
cargo run --locked -- --random 42
cargo run --locked -- --factions survivors mutants --arena random:42
~~~

For [multiplayer](multiplayer.md) both players supply the same selector.
Start the host first and wait for both lobbies before pressing Enter.

~~~powershell
cargo run --locked -- --host 127.0.0.1:47690 random:42
cargo run --locked -- --join 127.0.0.1:47690 random:42
~~~

Each side independently resolves the map. The handshake checks its SHA-256,
the gameplay seed and both faction IDs. A different map stops the match
before tick zero.

## Export, edit and replay

The headless tool writes a new [version 1 map](navigation.md) and refuses
to overwrite an existing file. Open it in the [editor](editor.md), then
use F6 to try a skirmish. Save edits before launching from the command line.

~~~powershell
cargo run --locked -p cco_headless -- --generate 42 target/arena.json
cargo run --locked -- --editor target/arena.json
cargo run --locked -- --arena target/arena.json
~~~

The interactive client uses the selected number for map generation and
AI timing. File-based interactive matches retain gameplay seed 9. In the
headless tools the match seed and terrain selector are separate, so you
can vary AI timing on the same terrain. Duel, tournament and training
commands all accept `random:SEED` in the optional map position.

~~~powershell
cargo run --locked -p cco_headless -- --factions survivors mutants --duel neon argon 42 normal target/run42 random:42
cargo run --locked -- target/run42/match.json
cargo run --locked -p cco_headless -- --inspect fixtures/arena42.json 100
~~~

A recording embeds the map and both players' actual commands. Playback
requires neither the source file nor the bot profiles. The [seed 42
fixture](../fixtures/arena42.json) ends on tick 385 with red winning and
state hash `7d4c699418238a72`.

## Generation and placement

[Map::arena](../crates/cco_core/src/map/arena.rs) uses a local SplitMix64
stream with wrapping integer arithmetic. It paints one half of each feature
and rotates it 180 degrees around the grid center. The 24 by 24 terrain
contains rock clusters, lakes and a river with two mirrored fords of varying
width and an optional central crossing. The generation pass clears both
settlements and connects their scout positions and factory exits to the
fords. Every seed finishes in bounded work without random retries.

Blue's 3 by 3 HQ starts at (3, 10 + d), where d ranges from -4 through 4.
The blue scout is at (7, 11 + d) and the well at (1, 8 + d). Red's cells
are rotated copies. Pads, tanker lanes and eight factory exits move with
their HQ. Press P to choose sites manually during a match. The map stores the
two bases and scouts in blue-first order. Duel validation derives the
deployment from these placements and checks both wells, pads, lanes
and primary exits. The AI checks reachability with the reserved sites
blocked. For a terrain edit, keep those tiles and routes intact.

The original `--seed` and `--map` options still open the navigation
sandbox. Its six-unit generator and older recordings keep their original
behavior.
