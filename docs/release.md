# CrushConquerAndObliterate Rust | Windows test build

This is a local release candidate for Windows x86-64. Use a current graphics
driver with Vulkan or DirectX 12 support. Extract the entire ZIP into a writable
folder. Keep the two executables, assets and documentation together.
Open **cco_game.exe** and press **Enter** for a Series 9 skirmish. The game
loads its 60 verified GLBs beside the executable. Rust, Blender, .NET and
the original game files are not part of the runtime setup.

## Play

See `docs/terrain.md` for optional PNG ground textures. Put these in the
`assets/terrain` folder beside the models and restart the game.

Press **R** in setup to preview a new random map. Press **T** to return
to The Basin. See docs/arenas.md to reproduce or export the selection.

Use **F** to select blue and **G** to select red before pressing Enter.
Survivors and Mutants temporarily use the Series 9 models and build order.
The optional Relay test faction uses other Series 9 models. Build Works
with **2** and then a Pump with **1**. See docs/factions.md for details.

For Series 9 build a converter with **1**, a factory with **2**, then scouts or strikers
with **3** or **4**. Toggle manual placement of sites 1 and 2 with **P**.
Use **Tab** to see advanced orders. Place a turbine or depot with **5** or
**6** and a left click. Train a Reaper or SysTech with **7** or **8**.
Build a glider with **9**. Select ground units and right-click a friendly
glider to board. Select the glider, right-click its destination and press
**U** to unload on landing. See docs/skirmish.md for capacity and landing rules.
Press **Tab** to cycle production pages. **J** places the lab and **K**
the macro factory. **N**, **V** and **Y** train additional units. Research
refining with **R**, automation with **E** and depot overhaul with **O**.
**Z** places a wall, **T** an arc tower and **G** a solar tower. Hover
over your tower to inspect coverage. See docs/skirmish.md for requirements.
During a match **F** cycles compact, line and column formations. Drag to select and right-click to move. **Shift + right click** appends a waypoint. **H** halts a selection. **Q** sends
combat units to the opposing headquarters. **X** cancels the last purchase.
Pan with **WASD**, zoom with the wheel and change projection with **I**.
**Space** pauses offline games. **M** toggles audio in setup or pause.
**F5** saves an offline skirmish to `saves/quick.json`. **F8** in setup or
pause restores that slot and waits for **Space**. See docs/skirmish.md.
**F9** saves completed ticks into the current working directory under
`target/last-match.json`. **F12** captures a frame. Both shortcuts replace
previous output. Network games keep separate host and guest files.

Press **F10** in setup to watch the latest local F9 recording. Click the
timeline to seek. **Space** pauses or resumes. **Left/Right** step one
tick. Hold **Shift** to jump ten seconds. **Up/Down** adjust speed and
**Esc** returns to setup. See docs/review.md for other recordings.

Press **C** in setup to browse local maps. Use **Page Up**, **Page Down**,
**1–8** and **Esc**. Select the included synthetic ford or copy converted
JSON files into local-maps/singleplayer or local-maps/multiplayer. Start
the game from the extracted directory. The editor can open a layout with
`.\cco_game.exe --editor PATH`. Press P to see ground access. The optional
converter and the imported maps stay outside the package. See docs/map-import.md.

Run these examples from a PowerShell prompt in the extracted folder.

~~~powershell
.\cco_game.exe
.\cco_game.exe --factions survivors mutants
.\cco_game.exe fixtures\network.json
.\cco_game.exe fixtures\series9.json
.\cco_game.exe fixtures\airlift.json
.\cco_game.exe --arena local-maps\ford.json
.\cco_headless.exe --prepare local-maps\ford.json target-ford.json
.\cco_game.exe --random 42
.\cco_headless.exe --generate 42 arena.json
.\cco_game.exe --arena arena.json
.\cco_game.exe --seed 42
.\cco_game.exe --editor basin-edit.json
.\cco_headless.exe --inspect fixtures\network.json 80
.\cco_headless.exe --benchmark
~~~

For multiplayer, run these commands in separate terminals. The blue host
starts first. Press Enter in each window. For a trusted LAN, replace loopback
in both commands with the host's numeric LAN address. Traffic is unencrypted.

~~~powershell
.\cco_game.exe --host 127.0.0.1:47690
.\cco_game.exe --join 127.0.0.1:47690
~~~

See README.md and the docs directory for full controls, limitations and the
multiplayer protocol. In source examples replace `cargo run --locked --` with
`.\cco_game.exe` and `cargo run --locked -p cco_headless --` with
`.\cco_headless.exe`.

## Verify the package

Compare the archive SHA-256 with its sidecar using Get-FileHash. After extracting
the package run `.\verify-release.ps1` from PowerShell. It verifies all
listed files and runs a live match, graphical and headless playback and a
two-client loopback match. It also plays a mixed AI duel recording and
checks a second duel on an exported random map. The ford test resolves a terrain layout and verifies its graphical replay. The script prints a new temporary directory for
logs, screenshots and recordings. It leaves the extracted folder unchanged.
Run the check on a fresh Windows installation for independent release sign-off.

## Content and distribution

This build is for local evaluation. Do not publish the archive before checking
model redistribution terms, source provision and dependency notices. See
docs/assets.md, LICENSE, docs/FONT-LICENSE.txt, dependencies.csv and
THIRD-PARTY.txt. No public release or installer is produced.
