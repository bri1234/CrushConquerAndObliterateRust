# Offline terrain import

This milestone covers the physical layout of KKND2 single-player and
multiplayer maps. A version 2 landscape opens in the editor and the
headless inspector. It has no scripted objectives, actors, bases, player
assignments or victory rules. M19 resolves a standalone version 3 skirmish
from a version 2 document. Original version 1 battlefields remain playable.

## Convert a directory or one map

From the Rust workspace, pass a source directory and a **new** destination.
The first command below assumes a sibling installation directory called
`KKND Krossfire`. Use the actual path on your machine.

~~~powershell
cargo run --release --locked -p cco_import -- "../KKND Krossfire/LEVELS" local-maps
cargo run --release --locked -- --editor local-maps/multiplayer/mlti_01.json
cargo run --release --locked -p cco_headless -- --map local-maps/singleplayer/robo_01.json
~~~

For a single file, choose another new directory.

~~~powershell
cargo run --release --locked -p cco_import -- "../KKND Krossfire/LEVELS/Multi/mlti_11.lpm" local-maps/second-run
~~~

The importer walks directories recursively, skips symlinks inside them and
handles extensions case-insensitively. It writes one JSON file per level
under `singleplayer` for LPS or `multiplayer` for LPM. Each filename keeps
the source stem. A name collision is reported as an error. Every generated
file is reopened and compared before it counts as a success.

Read `report.json` in the output directory for dimensions, counts, ground
region sizes and errors. The converter continues after a bad file and
returns a failure status when any conversion fails. Unknown terrain bytes
are listed with zero-based (x, y) coordinates. A failed terrain conversion
does not silently replace unknown cells with open ground.

The files in `local-maps/` are ignored by Git. Keep any edits you want to
preserve there or in a separate working directory. The portable game
includes the landscape reader. Only the development workspace includes the
converter. Neither the source levels nor the local exports are packaged.

## Play a skirmish

Press **C** in setup to list JSON maps under the current working directory's
local-maps folder and its singleplayer and multiplayer subfolders. The importer
report is excluded. Page Up and Page Down cycle pages. Click a row or use
**1–8** to preview a map. Press **Esc** to return without changing setup.
Select factions and difficulty, then press **Enter** to play. A malformed
map leaves setup unchanged.

A direct launch, an optional export and a reproducible AI duel use the same
deployment algorithm. The example ford is synthetic. The packaged build
stores its copy under local-maps. The output file and duel directory must
be new.

~~~powershell
cargo run --release --locked -- --arena examples/ford.json
cargo run --release --locked -- --arena local-maps/singleplayer/robo_01.json
cargo run --release --locked -p cco_headless -- --prepare local-maps/multiplayer/mlti_01.json target/sites.json
cargo run --release --locked -p cco_headless -- --duel neon argon 42 normal target/layout-duel target/sites.json
cargo run --release --locked -- target/layout-duel/match.json
~~~

A prepared scenario and a recording both embed the resolved map.
No source layout is needed for subsequent playback. Both converted terrain
and prepared maps work with [network sessions](multiplayer.md#imported-terrain).
Navigation practice uses the same deployment through `--map`. The headless
`--map` command continues to inspect the raw terrain and connected regions.

### Deployment rules

- Select the most distant pair of recorded starts by Manhattan distance.
  Without starts, use the northwest and southeast corners as preferences.
  Actual HQs may move to fit the surrounding terrain.
- Each player needs an 8 by 10 camp envelope with valid foundations,
  a tanker lane, a scout and a factory exit. Prefer separated camps
  before trying closer sites. Check the route after reserving both
  camps. Reject maps with no usable pair. Preserve every water boundary
  and cliff without cutting a new route.
- Reserve a deposit's containing cell. Prefer existing wells. With authored
  starts a site needing a new well receives a 12-tile distance penalty.
  Without starts an existing well takes priority. Each side serves one
  well. The other deposits stay on the map. A missing supply point is
  added only to the playable copy. `--prepare` reports its added well count.
- Ground units use bit 1. No-build, swamp and shallow-water tiles admit
  movement but reject construction. Transport gliders can cross obstacles.
  The source layout and all subcell markers stay unchanged.
- The version 3 map stores ASCII rows. A–Z and 0–9 encode the 36 surfaces
  in `Surface::TABLE` order. Oil cells use `o`. The existing version 1
  brush codes are also accepted. Layout, map and replay versions are
  independent. The campaign scripts, authored enemies and mission objectives
  are outside this two-seat skirmish mode.

## Inspect and edit

Cyan diamonds mark starts. Gold squares mark oil deposits. Dark brown
marks cliffs, blue shows water depth and light tan highlights roads.
Hover over a cell to see its coordinate, terrain type, movement mask and
building eligibility. Terrain editing preserves the landmark positions.

| Input | Effect |
| --- | --- |
| Page Up / Page Down | Zoom in or out around the pointer |
| Arrow keys / Home | Pan or fit the complete landscape |
| P | Toggle the ground access view. Teal cells accept movement bit 1. |
| 1 through 9 | Select a common terrain brush |
| Middle click | Sample any terrain type, including directional slopes |
| Left drag / Right drag | Paint the selected surface or clear to open ground |
| Z | Undo |
| F2 / F3 | Save to the current file or reload from disk |

Use `--editor` to open a landscape. **F5** starts navigation practice and
**F6** opens a skirmish on a private copy including any unsaved edits.
These actions keep the editor document in its original format. A tiny
layout can still be inspected and edited even if no camps fit.

## Data contract

The root fields are `version` (2), `width`, `height`, `rows` and
`landmarks`. Each dimension ranges from 1 to 255 tiles. Rows run from
top to bottom with x increasing to the right. Each cell has a named
[Surface](../crates/cco_core/src/landscape.rs). Each marker carries a
`kind` of `start` or `oil` and an `at` pair in 1/256 tile units.
The top left is (0, 0). An example synthetic map follows.

~~~json
{
  "version": 2,
  "width": 3,
  "height": 2,
  "rows": [["road", "shallow_water", "road"], ["open", "cliff_east", "open"]],
  "landmarks": [{"kind": "oil", "at": [640, 384]}]
}
~~~

The reader follows the C# project's ContainerFormat, MapdFormat,
CplcFormat and KkndEntityImporter rules. The container uses a big-endian
body length and little-endian chunk metadata. The importer accepts raw
chunks and compressed chunks with overlapping backward copies. Both file
and expanded body are limited to 32 MiB each. Export pointers are checked
against their enclosing section. A cyclic placement list fails conversion.

The first layer of MAPD export 0 contains the authoritative attribute
grid. All 36 codes are translated, including the eight directions each
for cliffs, slopes and sloping roads. Crossings follow the underlying
movement attributes. The importer reads explicit starts (8) and deposits
(16) from CPLC export 0 in linked-list order. It retains integer pixel
positions using eight subcells per original pixel. Other entity types,
mission logic and purely visual details are outside the layout format.

| Terrain | C# movement mask |
| --- | ---: |
| Open | 7 |
| No-go, impassable and cliffs | 0 |
| Trees, infantry-only and underground | 4 |
| Medium water | 6 |
| Deep water | 2 |
| No-build, road, swamp, shallow water and slopes | 1 |

A cell admits a movement mask when the intersection is nonzero. The
import report measures cardinally connected areas for bit 1. It counts
all regions, including isolated islands. The editor's palette is separate
from the traversal rules. Future project artwork can use the same named
surfaces without reconversion. The exported JSON contains no tile artwork,
palette, sprite or image references. The converter never follows image
pointers or decodes the graphic layers.

## Verification

The [local inventory](import-inventory.md) accounts for 51 single-player
and 15 multiplayer maps. An independent run of the existing C# readers
provided dimensions, row-major terrain hashes and ordered marker positions.
The converted files matched all 809,596 cells, 120 starts and 683 deposits.
A second comparison checked per-cell movement masks and all 1,915 ground
region sizes. The graphical editor saved and reopened private copies of
`robo_01` (38 Ã— 210) and `mlti_11` (180 Ã— 180).

The permanent workspace tests use synthetic containers and landscapes.
They cover malformed chunks and pointers, unsupported cells, marker order,
terrain masks, disconnected routes, save/reload and palette independence.
They require no installation of KKND2 or the C# application.
