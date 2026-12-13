# Map editor

For a version 2 landscape, use the [terrain layout controls](map-import.md#inspect-and-edit).
This page describes the version 1 and resolved version 3 scenario editor. For edits to detailed surfaces, use the original version 2 landscape.

~~~powershell
cargo run --locked -- --editor basin-edit.json
~~~

An existing file opens through the game's map reader. A new path starts
with a copy of the Basin. The editor uses the same [map format](navigation.md)
as the client and the headless simulator.

![Map editor after painting and reloading a water tile](editor.png)

| Input | Effect |
| --- | --- |
| 1 to 4 | Choose sand, rock, water or oil |
| 5 or 6 | Add a blue or red scout |
| 7 or 8 | Place a 3 by 3 HQ with its northwest corner under the cursor |
| 9 | Remove a unit or building |
| Left drag / right drag | Apply the current brush / restore sand |
| Z | Undo |
| F2 / F3 | Save to the selected path / reload from disk |
| F5 | Play the current map in the navigation sandbox |
| F6 | Open skirmish setup if the map passes skirmish checks |

Clicking a palette entry also changes the brush. Invalid edits leave the
document unchanged. Add a replacement scout before deleting the last scout
of a team. Saving checks whether the on-disk contents changed outside the
editor. Save before closing. Playtests use separate temporary files and
leave the user's map untouched. Close a playtest before launching another.

## Validate and launch

~~~powershell
cargo run --locked -p cco_headless -- --map basin-edit.json
cargo run --locked -- --map basin-edit.json
cargo run --locked -- --arena basin-edit.json
cargo run --locked -p cco_headless -- --duel neon helium 77 normal target/edited-match basin-edit.json
~~~

Navigation accepts rectangular battlefields. Page Up, Page Down, Home and the arrow keys adjust the view on both file formats. For skirmishes start from
The Basin or an [exported random arena](arenas.md). Keep that layout's
HQs, scout positions, service lanes, wells, pads and primary exits.
Maintain a connected route for both scouts and factory exits. Extra oil
markers do not add tanker routes.

The graphical smoke test used a new file, painted water at (7,3), saved
and reloaded it, then launched both clients. With CCO_SMOKE set the editor
performs that edit only for a new path and captures target/editor.png.
Leave the variable unset during normal authoring.
