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

## Rectangular battlefields

Version 1 uses the ASCII row length and row count as width and height.
Each axis accepts 1 through 255 tiles. Empty, ragged and oversized grids
are rejected. A valid navigation map also needs a spawn for each player.
The original river generator still uses 24 by 24 and the same seeds.

~~~powershell
cargo run --locked -p cco_headless -- --generate 42 target/wide.json 72 36
cargo run --locked -- --editor target/wide.json
cargo run --locked -- --arena target/wide.json
cargo run --locked -p cco_headless -- --duel neon argon 42 normal target/wide-match target/wide.json
~~~

The optional width and height select a generator with two clear approaches
and a connecting road. It needs at least 18 by 10 cells. The destination
must be new. A duel uses two disjoint 8 by 10 camp envelopes around the
authored 3 by 3 HQs. Supply lanes, factory exits and scouts use local offsets,
rotated for red. The camera starts over the local settlement. The radar and
editor preserve aspect ratio and exclude margins from picking.

Navigation, sight, construction and flight use the actual row stride.
Formation distances use wider arithmetic for opposite corners. The tests
include a 255 by 255 grid, a 38 by 210 battlefield, recovery mid-route
and a guest move beyond column 24 on a 72 by 16 battlefield.

The seed 42 example above ran through tick 325. Both seats delivered 600 oil.
The graphical replay and headless simulation ended at hash `3b46569d67b72044`.
