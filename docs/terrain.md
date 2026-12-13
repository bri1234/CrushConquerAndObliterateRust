# Terrain artwork

![The ford at tick 100 with generated terrain](terrain.png)

Run `cargo run --locked -- fixtures/v4-ford.json` to view the synthetic
ford. The same painter handles native maps and prepared landscapes. It
runs entirely in the graphical client. Movement, construction, visibility
and replay hashes come from the simulation. The minimap and map editor
retain their strategic colors even when custom art is installed.

## Install a texture

1. Place an original PNG in `crates/cco_game/assets/terrain/` when using
   Cargo or `assets/terrain/` beside the installed executable.
2. Use a lowercase name from the table. Restart the game to reload.
3. Check both the native Basin and the ford. Remove a file to return
   that material to the generated appearance.

Use a square, seamless, top-down image, ideally 256 × 256 pixels in sRGB.
The accepted side length is 8 through 1024 pixels. Files above 8 MiB
and images exceeding the decoder budget are rejected. Each image repeats
over four by four map cells, with north at the top and east at the right.
The camera projects the finished plane. Do not pre-skew the artwork.
Opaque pixels replace the generated base. Transparent pixels retain it,
so an overlay can keep procedural detail such as wheel tracks.
Edge transitions, shoreline highlights, oil rings and fog are applied
afterward. Missing files are optional. A decode error produces a warning
and falls back for that material alone.

| PNG | Map surfaces |
| --- | --- |
| `sand.png` | Native sand and open ground |
| `dirt.png` | No-build terrain |
| `rock.png` | Native rock, no-go and impassable terrain |
| `cliff.png` | All cliff directions |
| `trees.png` | Trees |
| `grass.png` | Infantry-only terrain |
| `road.png` | Roads and all downhill roads |
| `swamp.png` | Swamp |
| `shallow.png` | Shallow water |
| `water.png` | Native and medium water |
| `deep.png` | Deep water |
| `slope.png` | Downhill terrain without roads |
| `tunnel.png` | Underground terrain |
| `oil.png` | Playable oil wells |

The renderer groups directions into shared flat materials. It does not
simulate elevation. Source markers remain map data. Only playable wells
receive the ring. No legacy image, tile index or source archive is loaded.

## Rendering and verification

The ground texture has up to 40 texels per cell and at most 2048 along
its longest edge. Artwork is filtered to the active pitch. A map switch
invalidates cached pixels. A visibility change repaints affected cells
and, when discovery changes, adjoining edges. Unknown ground has a solid
color and supplies no material to its neighbors. Explored ground retains
one third of each channel. These rules also apply to custom artwork.

Run `cargo test --locked -p cco_game terrain::` for CPU pixel comparisons,
PNG validation, fallback, fog and full versus incremental repainting.
The package script copies only recognized PNG filenames and includes
them in the release checksums. Review redistribution rights before
packaging custom artwork. The default distribution uses generated terrain.
