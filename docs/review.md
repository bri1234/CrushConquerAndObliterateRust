# Review a recording

Press **F9** during a local game to export completed ticks. Press **F10**
in skirmish setup to watch `target/last-match.json` from the same working
directory. To open another file, pass the path as the only argument.

~~~powershell
cargo run --locked -- fixtures/v4-ford.json
.\cco_game.exe fixtures\airlift.json
~~~

Use the first command in the Rust workspace or the second in an extracted
Windows package. The viewer accepts mapped navigation, skirmish and duel
recordings, including LAN archives. Small simulation-only fixtures remain
available through `cco_headless`. To resume an active offline game with
control of your units, use the [F8 save slot](skirmish.md#save-and-resume).

## Controls

| Gesture | Result |
| --- | --- |
| Space or Play/Pause | Toggle playback. At the end, replay from the beginning. |
| Click the progress bar | Seek to the nearest completed tick and pause. |
| Left / Right or the single arrows | Step one tick backward or forward. |
| Shift + Left / Right or the ten-second buttons | Jump 50 ticks, clamped to the available range. |
| Home / End | Jump to tick zero or the last available tick. |
| Up / Down | Increase or decrease speed through 0.25×, 0.5×, 1×, 2× and 4×. |
| Click the speed button | Cycle through those rates. |
| WASD, wheel, I | Pan, zoom or toggle projection, including during pause. |
| Esc | Return to setup at normal speed. |

Review uses the blue perspective and its original exploration history.
Select a visible friendly unit to inspect health in a battle. Movement,
production, quick saves and F9 export are disabled during review. The
recording is read-only. You can still capture the current view with F12.

## Determinism and cost

Playback consumes the recorded orders, including any external AI or LAN
orders. The viewer does not run an external controller. A forward jump
simulates from the current boundary. A backward jump reconstructs tick
zero with the recording's original rules and simulates to the target.
This avoids a second history of complete worlds. The cost of a backward
jump grows with its destination tick.

During a long seek the UI shows progress and yields between batches of
approximately six milliseconds. A single simulation step always finishes.
Press Space to start playing from the boundary reached so far. Seeking
discards old selection, interpolation and effect data. Intermediate steps
produce no playback tones or hit flashes. The camera stays in place. The
timeline initially uses the declared duration. If a battle ends earlier,
the viewer remembers that last tick for subsequent jumps.
