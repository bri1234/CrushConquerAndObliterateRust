# M5 commanders and training

Run the graphical client with `cargo run --locked`. Press B to change the
opponent, L to cycle difficulty and Enter to start. Script retains the M4
baseline. Choosing a level while Script is selected switches to Neon.
The interactive seed is 9 for authored maps. On [random maps](arenas.md)
the displayed seed controls terrain and AI timing. F9 captures the actual commands from both players.

## Reproduce a match

Run from the repository root in PowerShell. Duel and training commands create
a new output directory. Choose a new name on each run.

~~~powershell
cargo build --locked --release -p cco_headless
$runner = './target/release/cco_headless.exe'
& $runner --duel neon argon 20730123 normal target/opening
& $runner --inspect target/opening/match.json 40
cargo run --locked -- target/opening/match.json
~~~

The duel writes profiles.json, match.json, result.json and decisions.jsonl.
The decision rows capture current credits, pending cargo, visible contacts,
force size, product, economic reason, maneuver and any interception target.
The inspector prints nonempty event batches through the requested tick,
then the hash, result, economy, queues and visible contacts. Omit the tick
for the whole recording. Replay uses recorded commands without loading a bot.
A checkpoint restores those commands, not a live controller's internal memory.

## Tournaments and parameter search

~~~powershell
& $runner --tournament 42 3 normal
& $runner --train xenon 9 2 normal target/search
& $runner --duel target/search/profile.json helium 11 normal target/holdout
~~~

The tournament runs all 12 ordered pairings per round. Each round increments
the starting seed. Both seats share the same opening jitter, derived from
the seed, so the map and timing stay paired. Results are JSON lines with
one record per match followed by four score rows. Wins earn three points,
draws one. Append a compatible [map file](editor.md) to any command above.

Training compares the default profile with combinations of wave size
2, 3 or 5 and a scout every 0, 2 or 4 units. Zero selects strikers.
Each candidate plays every other bot in both seats on every training seed.
Points determine rank, followed by aggregate HQ integrity margin and stable
candidate order. The top profile faces the same rivals on a separate seed.
The run directory contains the map and configuration in run.json, ranked
scores in scores.json, the reusable profile and validation.json. The
workflow does not automatically replace installed presets.

The original scout-only Xenon candidate lost all 12 training matches on
seeds 9 and 10. The selected two-unit striker wave won 10, drew one and lost
one, then won six on seed 11. That configuration is now the default. These
are narrow Basin measurements. They do not predict performance on other maps.

## Strategy scope

The C# reference spans many unit types, camps, technology tiers and learned
models. M5 implements the subset supported by the Rust Basin rules. All
commanders scan the passable grid, check fixed construction pads, reserve
credits for prerequisites, forecast incoming tanker cargo and choose orders
from visible contacts. The map scan checks connected starting positions and
factory exits. Building placement is limited to the legal M4 pads.

| Commander | Current strategy |
| --- | --- |
| Neon | Adapt unit mix to narrow crossings and local threats. Lower the wave threshold when threatened. |
| Argon | Build a larger force on long approaches. Assign up to two units to intercept intruders. |
| Helium | Mix scouts and strikers. Recall the group for local defense. |
| Xenon | Send small, frequent waves. This is a new strategy because the local C# Xenon tree contained only build artifacts. |

The five settings use production percentages from GameAi.AiBotArgon's
AiSettings/argon.json. Costs and durations round upward. The human side
always pays normal prices. M4 has at most one economic choice per decision.
The old command limits and multi-route research rules do not apply here.

| Level | Decision interval in ticks | Cost | Build time |
| --- | ---: | ---: | ---: |
| Minimal | 10 | 150% | 120% |
| Low | 8 | 120% | 110% |
| Normal | 5 | 100% | 100% |
| High | 3 | 90% | 95% |
| Extreme | 2 | 75% | 85% |

## Reference comparison and verification

The sibling C# run under training-runs/neon-nn7-accepted/recordings/20730123
lists two Series 9 Neon controllers at normal difficulty. For player 2,
events.jsonl records a converter at tick 362, operation at 1956 and a macro
factory at 1962. The micro factory appears at 8282. Player 1 started a macro
factory earlier, while its converter was still under construction. The Rust
test projects player 2 onto the shared income-first sequence. The converter
starts at completed tick 1, becomes operational at 15 and the single factory
starts at 16. The Rust rule enforces that order for every strategy. Full C#
behavior, neural model training and parallel factory construction are outside
this comparison.

The [duel fixture](../fixtures/duel.json) records Neon versus Helium with seed
77 on an edited Basin. Red wins at tick 505 with 45 HQ integrity. The graphical
client and release runner agreed on all 505 tick hashes. The terminal hash
is 3ad5deb2e5664a0a. Debug and release also produced identical output for
36 matches starting at seed 20730123 on that edited map.
