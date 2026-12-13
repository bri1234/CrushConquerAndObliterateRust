# Offline terrain import

This milestone covers the physical layout of KKND2 single-player and
multiplayer maps. A version 2 landscape opens in the editor and the
headless inspector. It has no scripted objectives, actors, bases, player
assignments or victory rules. The current playable scenarios use version 1.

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

Use `--editor` to open a landscape in the graphical client. F5 and F6
playtests require a version 1 scenario. The editor never invents starts,
forces a square grid or applies the mirrored skirmish layout to an import.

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
`robo_01` (38 × 210) and `mlti_11` (180 × 180).

The permanent workspace tests use synthetic containers and landscapes.
They cover malformed chunks and pointers, unsupported cells, marker order,
terrain masks, disconnected routes, save/reload and palette independence.
They require no installation of KKND2 or the C# application.
