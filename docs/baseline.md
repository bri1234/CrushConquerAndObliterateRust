# Migration baseline

Reference revision 2144b2b6 in the sibling C# repository. The Rust workspace
lives at the root of CrushConquerAndObliterateRust. Keep the C# guidelines in
the sibling tree. Write Rust documentation, including private items, in English.

## Scope and evidence

| Delivery | Features | Reference tests or tools |
| --- | --- | --- |
| First skirmish | Pan, zoom, click and drag selection, shift selection, contextual left-click orders, movement and visibility | GameApp.Tests, UnitSubCellMovementTests, FogOfWarTests |
| First skirmish | Construction, production, harvesting, combat and a scripted opponent | OilConstructionExclusionTests, TankerSystemTests, CombatSystemTests |
| First release | Lockstep, recording, random maps, headless matches and review | LockstepGameStateTests, GameRecordingLib.Tests, GameMapGenerationLib.Tests, GameHeadlessApp.Tests, GameReviewLib.Tests |
| Later | Advanced queued orders, transports, repair, test arena, editor, optimization, full Argon, Helium, Neon and Xenon behavior, additional factions | AirTransportTests, MapEditorApp, GameAi.* suites |
| Retire | Installation discovery, sprite export, asset conversion and legacy level/sprite readers including CCS/CCO imports | GameAssetConversionLib, GameSpriteExportApp, GameRenderLib |

Keep the signed 32.32 coordinate convention of Fixed64 for future subcell
movement. Check arithmetic explicitly. Use integer ticks, stable entity order
and deterministic tie breaks. Keep GameStateHasher and GameStateSnapshotCodec
as behavioral references only. Save a versioned Rust command stream.

## Asset inventory

The Series9 source tree contains 96 GLBs including variants (6 aircraft,
20 buildings, 4 fences, 14 infantry, 24 prototypes, 8 towers and 20 vehicles).
Start with rechenzentrum, windturbine and ki_angriffsjaeger. Use one ground
unit per tile, Y up, center anchored, positive Z as the initial view convention.
Verify each export's facing before movement. Only stage models used by the game.
Record origin and verify redistribution terms before distributing assets.

Replace BuildingDefinitionCatalog sprite dependencies with tile footprints
and independent costs. Replace UnitIdlePoseAnimation frame timing with ticks
and visual clips. Derive selection from footprints and world bounds, docking
from explicit offsets, visibility from tile radii. Use generated ground and
synthetic maps initially. Final terrain, UI artwork, fonts, sound, music,
additional faction models and authored balance tables remain outstanding.

## Independent regression scenarios

Use seed 9, an empty 12 by 12 grid with zero-based coordinates and a fresh
state per row. These synthetic expectations isolate rules from legacy data.
They are not measured C# balance values.

| Case | Initial state and commands | Expected result |
| --- | --- | --- |
| Movement | Unit at (1,1), speed one tile per tick. Order (4,1) at tick 0. | After three ticks it stops at (4,1). |
| Construction | 100 credits. Place a 2 by 2 building at (2,2) for 40, then another at (3,3). | Only the first succeeds. Balance 60. |
| Collection | Empty tanker with capacity 10 at a deposit of 14. Load once, deliver once at an adjacent depot. | Deposit 4, tanker 0, depot gains 10. |
| Combat | Stationary target with 10 health, no armor, three hits of 4. | Health 6, 2, then removal with one destruction event. |
| Visibility | Scout at (2,2), radius 2 inclusive. Enemy at (4,2) moves to (5,2). | Initially visible, then absent from current contacts. |

## Provisional performance targets

First target Windows x86-64 MSVC, i7-13700H and RTX 4060 Laptop GPU at
1920 by 1080. Record the active adapter because Iris Xe is also present.
Aim for 16.67 ms per frame and under 10 ms per simulation tick in release
builds. Measure 1,000 visible units separately as a stress case. These are
engineering targets pending measurement.
