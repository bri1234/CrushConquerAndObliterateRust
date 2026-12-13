# M3 maps, navigation and input

Use [seeded skirmishes](arenas.md) for a generated match with production and victory conditions.

See [offline terrain import](map-import.md) for the version 2 layout format and its movement masks.

## Battlefield format

The [crossing recording](../fixtures/crossing.json) contains a standalone map
in its map property. Extract that object to try an edited map independently.

~~~powershell
(Get-Content fixtures/crossing.json -Raw | ConvertFrom-Json).map |
    ConvertTo-Json -Depth 10 | Set-Content -Encoding ascii target/map.json
cargo run --locked -- --map target/map.json
~~~

Version 1 accepts rectangular ASCII rows with 1 to 255 cells per axis. The original maps use 24 by 24. Coordinates [x,y]
start at the upper left of the minimap. Increasing x moves right on the
minimap and along world X. Increasing y moves down and along world Z.

| ID | Surface | Traversal |
| --- | --- | --- |
| . | Sand | Free unless occupied |
| # | Rock | Blocked |
| ~ | Water | Blocked |
| o | Oil deposit | Reserved for harvesting in skirmishes |

Each base has owner, at and size. Its square extends right and down from
the anchor. Each spawn has owner and at. Both owners (0 and 1) need at
least one unit. Spawns and bases must be disjoint, on sand and inside the
map. Spawn order assigns unit IDs starting at one. World::can_place checks
the entire proposed square against terrain, buildings and live units.

A navigation recording embeds this map or omits it to use the recording
seed. Generation advances a wrapping 64-bit linear congruential generator
once per row-major tile. The middle lanes stay open. Manual sessions embed
the generated layout in their recordings. M2 recordings retain their
original encoding and reference hashes.

## Movement and sight

The simulation runs at five ticks per second. A ground unit takes two ticks per
cardinal step in new games. At the midpoint it reserves both cells for
construction, production and landing. A following unit may start moving
into the vacated cell on the arrival tick. Halt and replacement orders
clear pending legs immediately and let the current edge finish. Combat
and sight use the last reached cell. Gliders and the automatic oil route
retain their original timing.

In compact formation, Seeders and SysTechs can share a destination with
friendly infantry. The four quarter-tile offsets follow the reference
order of northwest, southeast, northeast and southwest. The fifth unit
spills into a neighboring cell. Line, column and mixed ground selections
still spread out. Vehicles and opponents cannot take a free quadrant.
Only the destination can be shared during pathfinding.

The renderer interpolates between samples and rotates
the scout's local negative Z axis toward its next cell. It never writes its
floating-point position back into simulation state.

Uniform-cost breadth-first search implements the equal-cost case of Dijkstra
on this small grid. Neighbors are visited north, east, south, west. For an
unreachable destination, choose the reachable cell with the least Manhattan
distance to the goal, then the shortest route, then the lowest row-major index.
Resolve units by ascending ID. An earlier unit can free a cell for a later
one. Each accepted step reserves its new cell immediately. Legacy replay moves stop on a blocked step. New live orders use formation
slots. Press **F** during play to cycle compact, line and column. The axes
follow the minimap. Right-click to send the selection. Yellow rings mark the
individual destinations. The planner excludes occupied visible cells and
reserved sites, computes cardinal reachability and assigns slots in
stable order. A pairwise pass reduces crossing paths. If a unit cannot take
a step, it retries up to twelve blocked ticks. The budget belongs to that
order and survives checkpoint recovery. A persistent blockage may still need
another order. Live and network recordings store the resolved march orders.

Each team sees an inclusive radius of six tiles around scouts and base
centers. Explored cells retain dim terrain. Undiscovered cells reveal no
terrain. Contacts are generated only for current sight. Enemy models,
shadows and minimap markers disappear when contact is lost. Only friendly
controllable units are selectable. The minimap outline shows the projected camera bounds.

## Verification

Run the workspace tests and scripts/check-replays.ps1 from the repository root.
The crossing tests check occupancy after every step, a four-scout arrival
within one tile of the goal, a water target, a contested tile, visibility
after restore, minimap pixels and deterministic generated map playback.
The Bevy clock test compares every tick with direct simulation at simulated
4, 24, 60 and 144 FPS. The actual graphical replay and the headless process
also produced identical traces for all 35 ticks in the Windows debug build.

## Queued routes

Select friendly units and **Shift + right-click** on the terrain or radar to
append a stop. A normal move replaces the route. **H** halts the selection.
Yellow rings mark active goals, cyan rings mark pending waypoints. The lines
connect confirmed destinations. They do not predict the path around obstacles.

The limit of 32 includes the current destination, following the C# reference
`GameRules.MaximumRouteWaypointCount`. A full queue rejects the new order
without losing any stops. Each unit gets its own formation slot at each stop.
A completed or permanently blocked leg promotes the next one for the following
tick. Each new march leg gets twelve retries. An assault replaces routes.

The recording stores the resolved slots. The active goal and remaining queue
survive checkpoint recovery. Run `cargo run --locked -- fixtures/waypoints.json`
to follow a four-stop crossing. The integration tests cover overflow, ownership,
blocked legs, replacement, cancellation, checkpoint recovery and both LAN peers.
