# CrushConquerAndObliterate Rust implementation plan

**Status** — M27 through M31 are complete. See [production and building identity](docs/simulation.md#product-definitions-and-order-identity), [availability](docs/simulation.md#production-availability), [player orders](docs/simulation.md#player-orders), [replay modules](docs/simulation.md#replay-and-checkpoint-modules) and [verification](docs/verification.md#m29-through-m31).

M24 through M26 covered [industry](docs/skirmish.md#industry), [research](docs/skirmish.md#lab-research) and [defenses](docs/skirmish.md#base-defense). See [replay review](docs/review.md). See [save and resume](docs/skirmish.md#save-and-resume). See [terrain artwork](docs/terrain.md). See [subcell movement](docs/navigation.md#movement-and-sight). See [rectangular battlefields](docs/arenas.md#rectangular-battlefields) and [playing imported terrain](docs/map-import.md#play-a-skirmish). See [queued routes](docs/navigation.md) and [air transport](docs/skirmish.md#air-transport). See the [runtime model](docs/simulation.md#typed-runtime-model) and [navigation benchmarks](docs/performance.md#m15-group-navigation). See [formations](docs/navigation.md), [building placement and advanced production](docs/skirmish.md) and [verification](docs/verification.md). Survivors and Mutants use independent copies of the Series 9 roster. The [offline import](docs/map-import.md) covers terrain layouts. Independent clean Windows acceptance for M7 remains open.

Previous milestones cover the [migration baseline](docs/baseline.md), [renderer](README.md), [simulation](docs/simulation.md), [navigation](docs/navigation.md) and [Basin skirmish](docs/skirmish.md).

## Goal and scope

Build a standalone Rust version of CrushConquerAndObliterate (CCO). Preserve the
deterministic 2D simulation and the classic isometric view. Render the project's
3D units and buildings over a flat, textured landscape. Start with Series 9 and
add the other two factions as their models become available.

Use the C# implementation and its tests as behavioral references. Reuse algorithms
where they fit. Design Rust types around ownership, domain rules and measured costs.
Keep the C# application usable as a reference throughout the migration.

The Rust build, automated tests, game, editor and releases must work without
a KKND2 installation or its assets. Only the optional offline map importer
reads user-supplied KKND2 map files during conversion. The game loads the
resulting standalone CCO maps. Use project-owned or appropriately licensed
art, fonts, sound and music. Track missing assets explicitly.

## Architecture

Use a Cargo workspace with Rust 2024 and the stable toolchain. Record the tested
compiler and Bevy versions, commit the application lockfile and review upgrades
separately. Introduce crates when they have an independent responsibility.

| Area | C# reference | Proposed Rust responsibility |
| --- | --- | --- |
| Simulation | GameCoreLib | `cco_core` owns authoritative state, commands, ticks, rules and events. |
| World | GameMapGenerationLib, GameCoreLib/Navigation | `cco_map` owns terrain and generation. `cco_pathfinding` computes routes on the grid. |
| Presentation | GameRenderLib, GameApp | `cco_render`, `cco_ui` and `cco_audio` present the world through Bevy. `cco_game` connects them to the simulation. |
| AI and training | GameAi.*, GameHeadlessApp | `cco_ai` submits commands. `cco_headless` runs matches and training without graphics. |
| Recording and multiplayer | GameRecordingLib, GameCoreLib/Multiplayer | `cco_replay` records and verifies matches. `cco_network` transports validated commands and synchronizes peers. |
| Tools | MapEditorApp, GameReviewLib, GameToolsUi | `cco_editor` and review tools share the game's map and replay readers. |

Keep Bevy and GPU dependencies outside the simulation and headless dependency trees.
The simulation consumes ordered commands at fixed ticks. It publishes events and
read-only views keyed by stable entity IDs. Bevy maps those IDs to visual entities,
interpolates transforms between ticks and converts input into commands. Camera zoom,
animation timing and rendering frame rate cannot change match outcomes.

Use Bevy's renderer and glTF loader first. Consider custom wgpu work only after
profiling. Evaluate Serde for data files, tracing for diagnostics and egui for
developer tools. Keep Rayon out of order-sensitive simulation updates unless tests
demonstrate deterministic results.

## Milestones

M1 and M2 can proceed independently after M0. M3 joins both efforts. M4 delivers
the first playable skirmish. M5 and M6 can then proceed independently. Additional
faction content must not block the Series 9 release candidate.

### M0 — Establish the migration baseline

- Inventory existing C# tests, controls, game modes, map formats, bots and tools.
  Classify each feature as required for the first skirmish, later release or retirement.
- Trace dependencies on sprite dimensions, animation frames, installation paths
  and asset-derived values. Define independent footprints, selection bounds,
  movement speeds, action timings and attachment points in game units.
- Select small, reproducible scenarios using synthetic maps and project-owned data.
  Record seeds, command streams and expected outcomes from the C# logic where possible.
- Agree on target platforms, reference hardware, resolution and performance budgets.
  Document the Rust workspace location and scope the existing C# development rules
  to the C# project before adding Rust code.

**Exit criteria** — A feature checklist, asset inventory and repeatable scenarios
cover movement, construction, resource collection, combat and visibility. Each
unavailable reference result has a documented independent expectation.

### M1 — Validate the isometric renderer

- Inspect the GLB exports in `../models/Series9`. Define scale, forward axis,
  ground origin, footprint, material names, animation clips and variant selection.
  Keep Blender files as authoring sources. Stage portable GLBs under the game's
  asset root without relying on a developer's home directory at runtime.
- Render a textured ground plane and 3D models in one depth-tested scene.
  Map simulation coordinates to Bevy's XZ plane and reserve Y for visual height.
  Start with 45° yaw and 30° elevation for a 2:1 view. Compare against a true
  isometric elevation of about 35.26° before choosing the final angle.
- Test the control center (`rechenzentrum.glb`), wind turbine (`Operate-loop`)
  and aircraft (`Flight-loop`). Apply shared team-specific material variants
  to `TeamColor`. Compare standard and `_kantig` exports at gameplay zoom.
- Implement pan, zoom, ground picking, selection indicators, shadows and
  occlusion checks. Test tall buildings, overlapping units and aircraft.

**Exit criteria** — A standalone scene shows two independently colored teams,
animated models and a readable landscape. Clicking a known tile returns its
coordinates across the zoom range. Record screenshots, frame times and the
chosen projection. No legacy installation is present during the test.

### M2 — Build the deterministic simulation foundation

- Review `Fixed64`, `FixedVector2`, `LockstepGameState`, `GameCommandExecutor`
  and `GameStateHasher`. Specify rounding, overflow, random seeds, iteration
  order, simultaneous command ordering and entity ID reuse.
- Implement a headless fixed-tick runner with command validation, canonical
  state hashing, snapshots and replayable input. Keep floating-point rendering
  calculations outside authoritative state.
- Compare domain outcomes with M0 fixtures. Compare hashes between Rust runs
  using the same canonical encoding. Document intentional behavioral differences.

**Exit criteria** — Repeated runs of the same seed and commands produce identical
per-tick hashes in debug and release builds. Restoring a snapshot and continuing
reaches the same final state. The headless runner builds without Bevy or a GPU.

### M3 — Connect terrain, navigation and player input

- Define an independent map format with terrain IDs, passability, resources,
  spawn points and building footprints. Add a seeded generator and a hand-built test map.
- Port route finding, movement, collision handling and placement checks.
  Specify deterministic tie-breaking for equally good routes and contested tiles.
- Connect the renderer to simulation views. Add click and box selection, move
  orders, camera controls, minimap and fog of war. Apply visibility rules to
  selection, overlays and minimap contacts.

**Exit criteria** — A group reaches a reachable destination around obstacles,
handles blocked goals predictably and respects occupied footprints. The same
command recording produces matching hashes headlessly and at different frame rates.
Hidden enemy units cannot be selected or located through the minimap.

### M4 — Deliver a playable Series 9 skirmish

- Implement resource gathering, docking, delivery, construction, production
  queues, cancellation and technology prerequisites in dependency order.
- Add targeting, damage, destruction, victory conditions and a simple scripted
  opponent. Drive visual effects and audio from simulation events.
- Provide a match setup screen, resource display, build menu, selection details,
  order feedback, pause and results. Use clearly identified temporary assets
  for missing original project content.

**Exit criteria** — A player can start a Series 9 mirror match, establish an
economy, build a base, produce units and finish the match. A headless replay
reproduces the winner, final tick and resource totals.

### M5 — Restore AI, training and development tools

- Port shared terrain analysis, building placement, economy evaluation and build
  planning before migrating individual bot strategies. Start with one bot and
  compare its decisions with recorded C# scenarios.
- Add seeded batch matches, difficulty settings, diagnostic traces and replay
  inspection. Restore the remaining bots and optimization workflows according
  to the M0 checklist.
- Add map editing, validation, save/load and playtesting using the same map
  definitions as the game.

**Exit criteria** — A seeded bot tournament can run without a display and report
reproducible results. An edited map survives a save/load cycle and starts in both
the graphical client and the headless runner.

### M6 — Verify multiplayer and replays

- Implement lobby setup, map and ruleset identity checks, synchronized start,
  command exchange and lockstep progression on top of M2.
- Define handling for late, duplicate and invalid commands, disconnects and
  incompatible versions. Record the first divergent tick in synchronization reports.
- Version Rust snapshots and replays. Evaluate legacy file import separately.
  Do not assume binary compatibility with C# recordings.

**Exit criteria** — Two clients complete a match under simulated latency with
matching periodic state hashes. A replay reproduces the result. Incompatible
content is rejected before the match starts and an injected divergence is detected.

**Verification** — [M6 checks](docs/multiplayer.md#reproduce-the-checks) cover
two graphical clients, a delayed headless match, replay and checkpoint recovery,
incompatible peers and an injected divergence. Recording remains in `cco_core`
so the simulation and transport use the same validated input stream.

### M7 — Profile, package and verify the standalone release

- Benchmark representative bases, moving groups and large battles. Record CPU
  tick time, GPU frame time, frame-time percentiles, memory and loading time.
  Treat 1,000 visible units at 60 FPS as a provisional stress target on the M0
  hardware. Report the model mix, animation count, shadows, zoom and resolution.
- Address measured bottlenecks with shared meshes and materials, culling,
  terrain chunks, instancing or levels of detail. Recheck animated units separately.
- Package a portable build with an asset manifest and license records. Update
  setup instructions, controls and release documentation for the Rust version.
  Check all M0 release requirements and document deferred items.

**Exit criteria** — On a clean machine with no KKND2, Blender, C# runtime or
developer asset paths, launch the packaged game, complete a skirmish, replay it
and join a multiplayer match. Publish benchmark results and remaining limitations.

**Local evidence** — The extracted Windows candidate passed live skirmish,
graphical and headless replay and two-client lockstep checks with a system-only
PATH. This host also contains development tools. Sign-off requires repeating
the [portable check](docs/verification.md) on a fresh machine. External model
redistribution and third-party notice review remain separate publication gates.

### M8 — Add the other factions as content becomes available

- Define shared faction data contracts during M4. Validate them with a small
  synthetic second faction before the remaining models arrive.
- Import each faction's own GLBs, animations, economy rules and technology tree.
  Add explicit Rust behavior for unique mechanics where data alone is insufficient.
- Verify faction-specific AI, team colors, footprints, production and all matchups.

**Exit criteria** — Each available faction can complete a match against every
other available faction. No renderer changes are required for ordinary new models.

**Verification** — All 16 ordered faction pairings are covered by AI and TCP
tests with repeatable playback. Each placeholder faction has separate model
paths and a stable replay ID. Replace the copied art and implement the
distinct economic and technology rules as they become available.

### M9 — Generate playable skirmish maps

- Generate repeatable terrain with paired starting areas, two oil sources,
  connected crossings and enough space for every supported faction.
- Derive construction pads, tanker routes, factory exits and HQ targets from
  map placements. Keep The Basin and the navigation sandbox reproducible.
- Preview a map in setup, play by seed, export an editable document and
  support the same map in headless and network matches.
- Embed resolved maps in recordings and verify recovery from checkpoints.

**Exit criteria** — Seeded maps support harvesting, production, combat and
victory with AI and human controllers. Independent clients agree on every
tick. Previous fixtures retain their outcomes.

**Verification** — [M9 checks](docs/verification.md) cover 514 seeds, all
16 ordered faction pairs, a graphical network match and an AI replay
restored during a delivery. The generated grid remains 24 by 24 with
dedicated building sites and nine mirrored starting layouts.

### Map import — Import KKND2 single-player and multiplayer map layouts

This milestone precedes the final terrain artwork. The import
covers the physical layout of each map. Campaign objectives, scripted
events, unit rosters and mission logic remain outside its scope.

- Inventory the single-player and multiplayer maps and their format variants.
  Use the C# map readers as a reference for an optional offline converter.
- Preserve each map's dimensions, orientation and spatial relationships.
  Extend the versioned CCO map format to accommodate larger, rectangular
  and asymmetric maps without cropping, rescaling or imposing M9's mirrored
  starting layout. Keep existing version 1 maps and recordings readable.
- Translate terrain features into CCO terrain types and traversal rules.
  Preserve water boundaries, cliffs, roads, crossings, blocked areas,
  resource deposits and starting positions wherever the source records them.
  Report unmapped features with their coordinates for review in the editor.
- Exclude original graphics, including terrain tiles, textures, sprites,
  palettes and minimap images. Generate previews from the converted data.
  Store no references to original artwork or source archives in CCO maps.
- Display the imported layouts with the project's temporary terrain colors.
  In the later terrain artwork milestone, map the same terrain types to
  original CCO graphics without reimporting maps or changing pathfinding.

**Exit criteria** — Account for every single-player and multiplayer map
in an import report. Check dimensions, landmarks, passability and connected
routes against the source layouts. Verify that converted maps open, save
and reload in the editor with the source files removed. Confirm that
switching terrain artwork leaves the map data and traversal results unchanged.
Use synthetic fixtures for automated converter tests.

**Verification** — The [inventory](docs/import-inventory.md) accounts for all
51 single-player and 15 multiplayer maps. The C# comparison matched 809,596
terrain cells, their movement masks, 120 starts and 683 oil deposits. The
editor round-tripped rectangular and square layouts and switched terrain
palettes without affecting connectivity. Version 2 contains terrain and
landmarks only. M19 resolves playable scenarios separately at launch.

### M10 — Improve group navigation and collision handling

- Assign distinct reachable slots for compact, line and column formations.
- Avoid crossing paths, reserve steps and retry temporarily blocked moves.
- Record resolved destinations and synchronize them over TCP.

**Verification** — [Navigation](docs/navigation.md) tests cover stable slot
assignment, a one-cell corridor, exclusive occupancy, checkpoint recovery
and remote orders. Existing move recordings keep their original behavior.

### M11 — Allow free placement of economic buildings

- Preview and validate a chosen foundation before spending credits.
- Recalculate logistics, entry points and movement exclusions. Support
  cancellation, network orders and deterministic playback.

**Exit criteria** — Both seats can place economic buildings, receive
shipments and deploy units. Invalid sites leave the economy unchanged.

**Verification** — [Manual placement](docs/skirmish.md#choosing-a-site) tests
cover both players, a compact pump, edge placement, refunds, deployment,
resource conservation, checkpoint restoration and remote orders.

### M12 — Expand the Series 9 model roster

- Integrate additional project-owned building and unit exports with
  production, gameplay, animation, team colors and verified packaging.

**Exit criteria** — The new roles are usable during a match, survive
playback and appear in a standalone build.

**Verification** — [Series 9 demonstration](fixtures/series9.json) covers the
wind turbine, maintenance depot, Reaper and SysTech. The package check
captures [all four roles](docs/roster.png) and compares the terminal hash.
The new balance values are provisional. Bots still train the basic units.

### M13 — Type the simulation model

- Keep identity, ownership, health, time and spendable credits distinct.
- Store the mobile role on each unit. Track every paid building through one
  lifecycle, with one job timer and one site per building.
- Isolate historical serialization from gameplay. Keep existing input,
  checksum and checkpoint formats stable.

**Verification** — [Simulation model](docs/simulation.md#typed-runtime-model).
Both site modes and the M12 checkpoint are covered by regression tests.

### M14 — Separate responsibilities and improve error handling

- Separate production, logistics, combat, repairs and victory checks while
  preserving the simulation order. Separate UI composition from input,
  model rendering from startup, and protocol definitions from sessions.
- Make unavailable models explicit and keep game shortcuts independent of
  pointer hit testing.

**Exit criteria** — Exercise the unavailable roster and formation shortcut,
verify unchanged traces and pass workspace tests.

**Verification** — [Simulation boundaries](docs/simulation.md#module-boundaries)
and tests cover the missing visual, placement errors, formation shortcuts
over the side panel, and pause behavior. M12 traces still match.

### M15 — Measure and improve scaling

- Benchmark deterministic navigation at 100, 500 and 1,000 total actors.
  Document the supported population of a single map.
- Profile representative operations and reduce repeated work and allocations.
- Keep repeatable tests for behavioral equivalence and document measurement limits.

**Exit criteria** — Record comparable release measurements, run the workspace
checks and verify the portable game, network and historical recordings.

**Verification** — [M15 measurements](docs/performance.md#m15-group-navigation)
cover single orders, squads, detours and dense groups. The 1,000-unit case
uses two sequential 500-unit maps. Tests pin the M14 planner output for
64 generated maps and exercise isolated regions and blocked targets.

### M16 — Queue movement orders

- Resolve formations for successive waypoints, show confirmed routes and
  support replacing or stopping the selection. Preserve the active leg.
- Record and synchronize every order and validate checkpoint bounds.

**Verification** — [Queued routes](docs/navigation.md#queued-routes) follow
the C# 32-stop limit. [Crossing fixture](fixtures/waypoints.json) and tests
cover exact arrivals, halt, overflow, blocked stops and the guest seat.

### M17 — Add air transport

- Use the supplied Series 9 transport glider and independent placeholder
  copies. Support loading, flight over obstacles, landing and unloading.
- Respect passenger capacity, ownership, removal from ground play, loss
  of the carrier, recorded orders and checkpoint restoration.

**Exit criteria** — Demonstrate transport in the portable game, confirm
the remote seat and verify older recordings against the previous rules.

**Verification** — The [airlift recording](fixtures/airlift.json) crosses
water with a Scout. The [package check](scripts/verify-release.ps1) verifies
boarding, delivery and the final tick. Core and loopback tests exercise
checkpoint recovery and remote commands. See [evidence](docs/verification.md).

### M18 — Support rectangular battlefields

- Derive grid dimensions from validated rows and use them throughout
  simulation, AI, rendering, editor tools, replays and network validation.
- Keep the original Basin, seeded river maps and their recordings stable.
  Offer a reproducible rectangular generator.

**Exit criteria** — Exercise wide and tall maps, edge coordinates, both
economies, camera and radar mapping, checkpoint restoration and remote orders.
See [rectangular battlefields](docs/arenas.md#rectangular-battlefields).

### M19 — Play imported terrain layouts

- Resolve a two-player skirmish from an offline version 2 landscape without
  changing the source, loading legacy graphics or requiring a campaign script.
- Support local AI, network, editor playtesting and self-contained playback.

**Exit criteria** — Check the available single-player and multiplayer layouts
for valid starting sites, economy and connected ground routes. Test synthetic
documents in CI and keep local conversions outside the repository.

**Verification** — [Layout checks](scripts/check-layouts.ps1) ran a full AI
duel on each of the 66 local layouts. Both sides delivered oil in every
match. The two-client check used a source layout and its resolved scenario
on opposite peers. [Verification notes](docs/verification.md#m18-and-m19)
include the results and limits. Campaign objectives remain outside this scope.

### M20 — Move units through subcells

- Advance ground positions in deterministic fixed-point increments and
  reserve in-progress crossings. Share four slots between friendly small
  units while vehicles keep a full footprint.
- Expose exact positions to the renderer. Preserve historical replays
  and verify checkpoint recovery, formation orders and multiplayer.

**Exit criteria** — Exercise shared destinations, contested cells, queues,
stops and recovery mid-step. Confirm old recordings and new lockstep games.

**Result** — Ruleset 3 uses two ticks per edge and four friendly SysTech
slots. [Verification](docs/verification.md#m20) covers the new results.
Older recordings retain their original timing.

### M21 — Extend terrain rendering and support custom textures

- Give native maps and imported surfaces consistent ground materials,
  transitions and readable landmarks. Keep fog and traversal independent.
- Allow original project artwork to override generated materials without
  editing maps, recordings or simulation code.

**Exit criteria** — Verify rendering on both map families, optional texture
loading, fallback behavior, fog and the standalone build.

**Result** — The [ground painter](docs/terrain.md) supports fourteen optional
PNGs, generated materials, fog-aware transitions and both map families.
See [verification](docs/verification.md#m21).

### M22 — Save and resume offline skirmishes

- Save an active local skirmish from the game, including its resolved map,
  orders awaiting the next tick, factions, speed, AI settings and progress.
- Load from setup or pause. Validate before replacing a live match and
  preserve the previous save when writing fails. Keep F9 replay export separate.

**Exit criteria** — Resume scripted and external opponents, compare subsequent
orders and hashes, reject damaged saves and exclude LAN and replay sessions.

**Result** — The [offline slot](docs/skirmish.md#save-and-resume) supports
the scripted game and bot skirmishes. See [verification](docs/verification.md#m22).

### M23 — Review recordings in the graphical client

- Provide a playback timeline, pause, single steps, jumps and speed controls
  for both navigation and skirmish recordings. Preserve read-only playback.
- Clear stale effects and interpolation on seeks. Keep the original recording
  usable independently of any saved game or local scenario.

**Exit criteria** — Compare forward, backward and terminal positions with
linear simulation for old and current formats. Verify controls in the client.

**Result** — The [viewer](docs/review.md) supports keyboard and pointer
navigation on mapped recordings from versions 1 to 4. See
[verification](docs/verification.md#m23).

### M24 — Expand the Series 9 roster

- Stage project models for two additional production sites and three mobile
  roles. Provide independent temporary copies for Survivors and Mutants.
- Use authoritative prerequisites, placement, deployment, transport and
  the existing FIFO. Expose all new roles through keyboard and panel input.

**Exit criteria** — Verify legal and rejected orders, exit allocation, costs,
model integrity, distinct team paths, checkpoint recovery and playback.

**Result** — [Industry](docs/skirmish.md#industry) adds two buildings and
three units. The tick 85 checkpoint restores while the macro factory is
under construction. Playback ends at tick 220 with hash `6e7b5ba03418c5ef`.

### M25 — Add a technology tree and building upgrades

- Research economic and production improvements at the lab, with visible
  prerequisites, costs and progress. Keep each upgrade unique per side.
- Apply bonuses only on completion. Support cancellation and save recovery.

**Exit criteria** — Verify dependencies, effects, duplicate rejection,
refunds, independent teams, AI-safe state, multiplayer and replay hashes.

**Result** — [Lab research](docs/skirmish.md#lab-research) upgrades the
converter, factories and depot. The research fixture resumes at tick 67
and ends at tick 210 with hash `50551f0a7a748a6d`. Tests cover refunds,
the guest commander, completion boundaries and the progress display.

### M26 — Build defensive towers and walls

- Place several independent defenses, protect supply and deployment routes
  and allow attacks to destroy defenses. Resolve automatic fire deterministically.
- Render construction, health and coverage using the same view as placement.

**Exit criteria** — Verify repeated placement and cancellation, visibility,
target choice, simultaneous damage, cleared cells, network and playback.

**Result** — [Defenses](docs/skirmish.md#base-defense) include repeatable
walls and two automated tower types. The [checks](docs/verification.md#m24-through-m26)
cover site identity, cancellation, simultaneous damage and both network seats.

### M27 — Centralize product definitions and producers

- Define a typed outcome for every faction blueprint. Use the same producer
  for unlock checks, deployment and research. Keep model assets and keyboard
  shortcuts in the client.
- Preserve prerequisite order, prices, timings and factory exit priorities.

**Exit criteria** — Check every product role across all four factions, both
factory perimeters, the lab and the original replay traces.

**Result** — [Blueprints](docs/simulation.md#product-definitions-and-order-identity)
now supply the product role and producer. Industry and research replays
preserve the original completion ticks and deployment positions.

### M28 — Bind orders to stable building identities

- Give accepted orders and buildings separate typed identities. Bind each
  job to its reserved foundation or operational producer.
- Use that binding for cancellation, completion and construction highlights.
  Reconstruct identities on restore without changing the saved format.

**Exit criteria** — Exercise repeated sites, cancellation, rebuilding on
the same tile, storage reordering and both network seats. Compare checkpoint
bytes and resumed traces with M26.

**Result** — The client and simulation resolve each job by building ID.
[Verification](docs/verification.md#m27-and-m28) covers repeated orders,
matching identities on both peers and unchanged M26 checkpoints.

### M29 — Type production availability and rejection reasons

- Return a production block enum with the missing prerequisite where relevant.
  Share it across placement, purchasing and the AI. Format messages in the client.
- Keep the order of legality checks and the existing user feedback.

**Exit criteria** — Test each reason, including competing failures, using
typed assertions in the core. Verify the panel and placement messages.

**Result** — [Production availability](docs/simulation.md#production-availability)
now reports a typed cause. Tests exercise all seven causes and the shared
client messages for panel input and placement previews.

### M30 — Share local and network command submission

- Route purchases, placement, movement, boarding and stop commands through
  one client entry point. Keep network batching and local replay submission
  in their respective adapters.
- Preserve seat ownership, command order and atomic rejection of full batches.

**Exit criteria** — Compare local and loopback orders, verify full batches,
and keep playback read-only.

**Result** — [Player orders](docs/simulation.md#player-orders) use a single
submission path. A loopback test fills a batch, verifies atomic group
rejection and compares both peers with an offline recording.

### M31 — Separate replay and checkpoint responsibilities

- Split input validation, ordered command insertion and checkpoint handling
  into focused modules behind the existing Replay API.
- Keep scenario startup, simulation ordering and historical formats stable.

**Exit criteria** — Verify historical recordings and malformed inputs,
cross-profile restore, offline AI resume, timeline seeking and network hashes.

**Result** — [Replay modules](docs/simulation.md#replay-and-checkpoint-modules)
share startup and stepping across live play and recovery. The [checks](docs/verification.md#m29-through-m31)
reproduced every M26 reference tick and checkpoint. The graphical viewer
and headless runner reached the same result after a backward seek.

## Engineering and documentation standards

- Write all source comments, Rustdoc, examples, architecture notes and developer
  documentation in English. Document public and private types, functions and
  methods. Explain invariants, units, coordinate conventions, error conditions
  and determinism requirements. Keep examples executable where practical.
- Favor small modules, explicit ownership, typed IDs and enums for domain states.
  Use recoverable errors for invalid input and missing assets. Avoid mirroring
  C# inheritance hierarchies or introducing abstractions without a concrete use.
- For each milestone, add unit tests for rules, integration tests for interactions
  and regression fixtures for corrected bugs. Record the reason for any change
  to a reference outcome.
- Run formatting, Clippy, workspace tests, documentation tests and Rustdoc with
  private items in continuous integration. Treat warnings and broken links as
  failures. Run a separate headless build and test without legacy assets.
- Mark a milestone complete only when its exit criteria are demonstrated and
  the relevant English documentation, test evidence and known limitations are current.
