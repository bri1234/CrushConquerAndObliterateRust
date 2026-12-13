# Skirmish play guide and simulation rules

The default Basin setup is a symmetric Series 9 match. See the [faction guide](factions.md) for alternate rosters. Blue is human controlled.
Red follows a fixed schedule. The [map](../crates/cco_core/src/world/basin.json)
and [example recording](../fixtures/basin.json) are original test content.
No installation or data from another game is used.

Press **R** in setup for a [random map](arenas.md) with an AI commander.
Press **T** to return to the scripted scenario described below.

## First match

Run `cargo run --locked`. Select **Start skirmish** or press H to learn at half
speed. Each side starts with one scout, 240 credits and 150 HQ integrity.
At normal speed there are five simulation ticks per second. Space pauses.
Use the command panel or its numbered shortcuts.

| Product | Cost | Ticks | Requirement |
| --- | ---: | ---: | --- |
| 1 Converter | 80 | 15 | One per player |
| 2 Factory | 100 | 20 | Completed converter |
| 3 Scout | 30 | 8 | Completed factory |
| 4 Striker | 60 | 15 | Completed factory |

The cyan squares are reserved building pads. The active site is amber.
By default construction uses the corresponding pad. Orders share a prepaid
six-slot FIFO. X cancels the last entry, including an active job when it is
the only entry, and returns its entire cost. A full factory perimeter pauses
deployment until a unit moves away. The panel shows the head of the queue,
its remaining time in normal-speed seconds and the total order count.

### Choosing a site

Press **P** to switch between automatic and manual sites. Select a building
with **1** or **2**, point at its northwest tile and left-click a green
preview to confirm. Red indicates an invalid position. Right-click or
Escape abandons the preview. X refunds the most recently queued order.
Computer opponents continue to use their designated sites.

Each cell must be visible, passable, free of units, outside other reserved
sites and clear of the starting scout cells. Both factories must retain an
exit connected to both starts. The converter preview includes a shortest
visible service lane to the well. Accepted sites reserve space immediately.
The original pad stays available for cancellation until construction ends.
Movement, factory exits, radar and tanker paths then use the new layout.
A longer lane adds four ticks per extra step to a return trip. A network
peer rechecks placement on the confirmed tick before debiting credits.

### Advanced orders

For Series 9, Survivors and Mutants, **Tab** changes the production page.
Keys **1** through **9** work on either page. The two extra buildings
always need a left click on a valid site, even when automatic pads are on.

- **5** places a wind turbine after the converter. Mobile orders paid for
  after completion take 80% of the difficulty-adjusted ticks, rounded up.
- **6** places a maintenance depot after the factory. It repairs friendly
  units within three Manhattan steps of its footprint by 2 HP per second.
- **7** trains a Reaper (Schnitter) at the factory after the turbine.
  It takes 18 ticks on normal difficulty and deals 7 damage.
- **8** trains a non-attacking SysTech at the factory after the depot.
  It restores 1 HP per second to other friendly units within two steps.

Repairs apply after damage every five ticks. Only the strongest effect
applies, up to maximum health. See [production costs](factions.md#economy-and-production).
Current bots use the basic production page. Run
`cargo run --locked -- fixtures/series9.json` for a 185-tick demonstration.

![Depot at left, turbine at right, SysTech beside HQ and Reaper in front](roster.png)

### Air transport

Press **9** after the factory completes to build a transport glider. The
provisional cost is 100 credits and 20 ticks on normal difficulty, or
16 ticks with a turbine. The glider has 28 HP and no attack.

1. Select ground units and right-click a friendly glider. Accepted orders
   reserve space immediately. Units approach and board once adjacent to
   the landed glider. A new move or halt releases a unit's reservation.
2. Select the glider and right-click the destination. Use **Shift + right
   click** to add stops. A glider crosses water, buildings and ground units.
   It attempts to land one tick after the final stop. If the ground is
   blocked, clear it or choose another landing site.
3. With one glider selected, press **U** or click **Unload**. An in-flight
   request waits for landing. Passengers leave in boarding order on free
   neighboring cells, scanning rows from top left. If space runs out,
   unloading resumes when cells become available. A new move or halt
   cancels the request.

The glider holds ten places. Provisional costs are one for a SysTech,
three for a Scout, four for a Striker and five for a Reaper. Carried units
retain their identity and health but provide no vision, attacks or repairs.
They are lost if the carrier is destroyed. Bots do not use gliders.

Run `cargo run --locked -- fixtures/airlift.json` to watch a Scout cross
the river. The selected glider shows the number of occupied places.

![A glider crossing the river with three of ten places occupied](airlift.png)

### Economy and combat

A converter starts an automatic tanker. It drives on an exclusive service
lane. On a default site it waits at the deposit, loads up to 40 units at phase 12 of a 20-tick
cycle, then docks at the converter and credits the cargo on phase zero.
Each field starts with 2,400 units. There is no passive income.

Advance with Q or select a smaller group and right-click a tile. Press **F** during play to change [formation](navigation.md). Combat units
automatically engage the nearest opponent within three Manhattan steps,
breaking ties by ID. With no nearby mobile opponent, they attack the
opposing HQ within four steps of its center. Every five ticks simultaneous
damage resolves. Scouts have 10 health and deal 2 damage. Strikers have 24
health and deal 5. Only trained units, starting scouts and HQs take damage. Tanker routes are automatic.

Red begins at tick 40. Every ten ticks it checks whether to build its
converter, factory or another striker. Every 140 ticks it sends its force
toward Blue. Both commanders use the same pricing and queue rules. Destroy
the opposing HQ to win. At 1,800 ticks remaining HQ integrity decides the
match. Equal values produce a draw, including simultaneous destruction.

## Industry

Press **Tab** to cycle production pages. The shortcut for each product
works from any page. **J** and **K** start a placement preview. Left-click
a valid site or press **Esc**. Sites are two tiles square and require at
least one reachable exit at each factory. Only finished buildings satisfy
prerequisites. These are provisional normal-speed values for Series 9
and both placeholder factions. Relay retains its original catalog.

| Key | Product | Needs | Credits | Ticks | HP | Transport places |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| J | Lab | Converter | 60 | 16 | — | — |
| K | Macro factory | Factory | 105 | 24 | — | — |
| N | Seeder | Factory and lab | 25 | 7 | 9 | 1 |
| V | Bulwark | Macro factory | 110 | 26 | 48 | 6 |
| Y | Radiator | Macro factory and lab | 75 | 17 | 18 | 4 |

The Seeder shares quadrants with friendly infantry and leaves the regular
factory. The two heavy units use the macro factory perimeter. A blocked
exit stalls the prepaid order until a free tile becomes available.
Play `fixtures/industry.json` to see all five additions.

## Lab research

Build the lab with **J**, then press **Tab** until Research appears.
Each improvement occupies the common queue. A disabled button reports
its first missing requirement. The queue shows research progress as a
percentage. **X** cancels the last order and returns its full price.
The lab accepts each technology once per team. The dependency check is
shared by the preview, recorded orders and both network seats.

| Key | Research | Requires | Credits | Ticks | Improvement |
| --- | --- | --- | ---: | ---: | --- |
| R | Refining | Lab and converter | 60 | 20 | Up to 50 oil per shipment instead of 40 |
| E | Automation | Refining and factory | 85 | 24 | 25% shorter training time at both factories |
| O | Overhaul | Refining and depot | 70 | 18 | Four HP per depot service pulse instead of two |

These provisional bonuses start at completion. Existing cargo and
previously paid jobs retain their original quantities and timings.
Automation applies after the turbine modifier. Each stage rounds up
to a whole tick. Construction and research receive neither speed bonus.
The current bots continue to use their existing production plans.
See `fixtures/research.json` for a complete progression.

## Base defense

![Arc and solar towers beside a four-segment wall](defenses.png)

Use **Tab** to show Defense, or press a shortcut directly. Left-click
to commit a valid one-tile site. Repeat for each wall segment or tower.
**Esc** or right-click cancels the preview. **X** refunds the newest
queued job. Older and completed sites remain in place. The command panel
shows how many are operational. Hover over an owned tower to see the same
tile boundary as in the placement preview.

| Key | Site | Needs | Credits | Ticks | HP | Range | Damage per pulse |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Z | Wall | Converter | 15 | 4 | 32 | — | — |
| T | Arc tower | Factory | 55 | 14 | 25 | 4 | 5 |
| G | Solar tower | Lab and turbine | 75 | 17 | 18 | 6 | 3 |

The normal sight, occupancy and connectivity checks apply to every paid
site. Keep oil lanes, factory exits and a route between starting positions
clear. A foundation reserves its tile immediately. Hit points and defensive
effects start at completion. Towers supplement vision with a circular
radius. Their engagement range uses cardinal distance and a diamond-shaped
outline. Walls block movement, while vision and fire pass over them.

Every five ticks, each tower selects the nearest enemy unit, breaking
ties by stable ID. Mobile units prefer opposing units, then defenses within
three steps, then the enemy HQ. Equal-distance defenses use purchase order.
Damage is simultaneous, including the last pulse of a destroyed tower.
A destroyed defense frees its tile. Earlier economic buildings retain
their existing rules. The automated opponent can attack defenses but does
not yet design its own base. Run `fixtures/defenses.json` for a demonstration.

## Save and resume

Press **F5** during an offline skirmish or use **Save game** in the
pause menu. This replaces the single slot `saves/quick.json` under the
current working directory. To resume, press **F8** in skirmish setup
or in the pause menu. Loading replaces the current match after validation.
The restored game stays paused until **Space**. You can copy the save
between installations of the same build. Start the game in the directory
containing the `saves` folder. The source map is not needed.

The save includes the original match horizon, seed, scenario, factions,
bot, difficulty, normal or half speed, elapsed ticks, and pending player
orders. The built-in Basin is identified by its scenario. Generated and
custom battlefields are embedded in full. Loading centers the camera on
your headquarters and clears the selection. Sound settings stay local.
Network matches, the navigation sandbox, results and replay playback do
not use this slot. **F9** still exports a recording for review.

The client writes and flushes a temporary sibling before renaming it.
Unreadable files, files above 32 MiB, incompatible versions and checksum
failures leave the current game untouched. The checksum detects accidental
changes. It is not a signature. The game regenerates red orders from the
recorded initial conditions, checks the entire command stream and verifies
the world hash at the saved tick. Changes to AI logic can therefore make
a save incompatible. An exported replay requires no AI reconstruction.

## Verification and limits

F9 writes completed commands to target/last-match.json. Play the recording
with `cargo run --locked -- target/last-match.json` or compare it using
`cargo run --locked -p cco_headless -- target/last-match.json`. A partial
recording stops at its saved tick. Script actions are derived internally.
Skirmish saves validate the complete bounded simulation prefix on restore.

The example wins at tick 210 with 60 and 40 credits, 360 and 280 delivered,
and 35 and 0 HQ integrity respectively. Its final state hash is
`b865322b351b758a`. The UI test drives the same purchases and assault through
the command keys, checks pause and restart, and verifies playback. The
rendered trace was compared with the headless process for every tick.
The automated graphical smoke mode uses a 100 ms frame step for skirmish
playback and captures target/basin.png and target/result.png.

![End of the reference match](result.png)

The GLBs come from the supplied Series9 exports. Audio
uses temporary synthesized tones. Impact lines and expanding rings are
temporary event effects. The default pads, short timings and synthetic economy
are tuned for this vertical slice. Navigation sandbox and M2 recordings
remain available independently.
