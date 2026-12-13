# Portable content inventory

The Rust workspace declares GPL-3.0-only. See LICENSE for the text. The
local build step packages the version-locked Windows dependencies' declared
license expressions and repositories in dependencies.csv. THIRD-PARTY.txt
collects available top-level notices and declared license files. The list
includes build dependencies. It is an inventory for review. Check missing
notices and corresponding source provision before distributing any binaries.

The 60 runtime GLBs include twenty-two distinct project-supplied Series 9 exports. The file
`crates/cco_game/assets.sha256` (bundle root `assets.sha256`) records the
SHA-256, runtime path relative to assets and origin relative to models.
M7 staged the six Series 9 roles. M8 adds six distinct stand-ins for
[Relay](factions.md) using feuerleitzentrale, oelfoerderanlage,
makroboterfabrik, radiator, robopanzer and mobile_oelfoerderanlage.
Survivors and Mutants each have nineteen independent copies of the default
Series 9 models. The [replacement guide](factions.md#replace-a-placeholder)
explains how to change one faction at a time.
M12 adds windturbine, wartungsdepot, schnitter and systech.
M17 adds transportgleiter with its Flight-loop clip.
M24 adds schuppen and saatstreuer and shares the existing makroboterfabrik,
robopanzer and radiator exports with Relay. Each placeholder has its own files.
M26 adds grenzwall, blitzgenerator and solarverstaerker to all three
production rosters. No new source art is needed for research.
TeamColor surfaces and the first clip on each mobile unit as well as the turbine and Relay HQ
are configured at runtime.
The M1 fighter preview is excluded. The model tree
has no verified redistribution grant for these files. Public distribution
remains pending confirmation from the rights holder.

Terrain textures, interface elements and simple tones are generated in Rust.
The default font comes from Bevy 0.20.1 bevy_text, FiraMono-subset.ttf,
copyright 2012–2015 The Mozilla Foundation and Telefonica S.A., SIL Open
Font License 1.1 or later per embedded font metadata. See FONT-LICENSE.txt.
The packaged fixtures are Rust simulation inputs. No original sprites,
maps, music, conversion tools, C# binaries or Blender project files are used.
