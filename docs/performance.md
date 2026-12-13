# Performance measurements

## M15 group navigation

Run `cargo run --release --locked -p cco_headless -- --benchmark` on a
quiet machine. The comparison used Rust 1.100.1 on the Windows development
laptop. For the reference, build commit `889fafd` with the same M15
`crates/cco_headless/src/benchmark.rs`. All final hashes matched across
three paired runs. Values below are medians of the three reported
percentiles in milliseconds. There is no hardware-dependent CI threshold.

| Commanded units and terrain | M14 plan p50 | M15 plan p50 | M15 plan p95 | M14 step p50 | M15 step p50 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1, wall | 0.0073 | 0.0034 | 0.0039 | 0.0034 | 0.0037 |
| 6, wall | 0.0403 | 0.0272 | 0.0308 | 0.0207 | 0.0136 |
| 100, wall | 0.7070 | 0.2241 | 0.2785 | 0.1207 | 0.1218 |
| 100, open | 0.6855 | 0.0458 | 0.0500 | 0.0978 | 0.0839 |
| 500, open | 3.5815 | 0.4578 | 0.5035 | 0.1036 | 0.0964 |
| 2 × 500, open | 6.9356 | 0.9224 | 0.9753 | 0.2187 | 0.1915 |

Each case starts with a warmup, then ten fresh runs of twelve ticks each.
The planner rotates compact, line and column formations and changes the
destination after six ticks. The wall spans rows 2 through 20 at x=12.
Planning measures `World::formation`. Stepping measures `Replay::step`
after enqueueing the orders. Input construction, hashing, networking,
graphics and AI are excluded. Each board has one extra observer. A 24 by
24 battlefield permits at most 576 occupied cells. The 1,000-unit case
sums two sequential 500-unit boards on one thread. Units on separate
boards never interact.

The planner now labels connected terrain once per region and ranks
available destinations once. Only tied ranks need path costs. On open
ground those costs equal Manhattan distance. Each group reuses a search
queue and keeps a region index per assignment. M14 stored 576 distances
per assignment, or 576,000 bytes for 500 units before vector overhead.
The pairwise crossing pass remains quadratic. Single-unit commands skip
sorting entirely. The main gain is in slot assignment. The historical
96-unit movement workload changed from 0.3685 to 0.3706 ms p50 and the
256-unit workload from 0.2491 to 0.2460 ms. Small changes of this size
should be interpreted with care.

The renderer and selection systems also reuse lookup tables. This CPU
benchmark makes no claims about changes to frame rate or GPU time.

## Historical M7 measurements

Windows 11 Pro x86-64, i7-13700H, 64 GiB, RTX 4060 Laptop GPU on Vulkan,
NVIDIA 610.74, locked Cargo release build. The integrated Iris Xe was not used.
Run from the repository root in PowerShell 7 with a 1080p or larger display.

~~~powershell
cargo build --locked --release --workspace
./scripts/benchmark.ps1
~~~

### Simulation

One warmup and ten timed runs per case. Times in milliseconds cover
`Replay::step`, including order dispatch and visibility updates. Order generation,
hashing, rendering and networking are outside the timed interval. The harness
checks the final hash on every run. The two navigation cases issue orders
to all blue units on every tick, switching destination every twelve ticks.
A dense grid can block units early, so search cost need not rise with population.

| Scenario | Ticks sampled | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| Complete network fixture, two bases | 1800 | 0.0011 | 0.0220 | 0.0240 |
| 96 scouts | 480 | 0.3831 | 0.5679 | 0.7741 |
| 256 scouts | 480 | 0.2545 | 0.4677 | 0.5833 |

All measured p99 tick times fit the provisional 10 ms budget.

### Rendering

These are synthetic 3D workloads without UI or gameplay logic. The 24 by 24
simulation cannot place 1,000 units. The renderer moves opposing formations
on the camera axes above a textured plane. Every center is inside the view.
The base includes two each of HQ, converter, factory, scout and tanker.
Other workloads alternate scouts and strikers with equal counts per team.
The last row disables clip playback while keeping the same formation motion.
All use the actual GLBs, shared materials, directional shadows, 45° yaw,
30° elevation, 1920 × 1080 and AutoNoVsync. Scale 1 spans ten tiles vertically.

| Scene | Models | Clips | Scale | FPS | Frame p50 / p95 / p99 ms | GPU p50 / p95 / p99 ms | Peak sampled MiB | Load ms |
| --- | ---: | ---: | ---: | ---: | --- | --- | ---: | ---: |
| Bases | 10 | 4 | 1 | 470.0 | 2.07 / 2.56 / 2.69 | 1.00 / 1.19 / 1.22 | 525 | 3490 |
| Moving group | 96 | 96 | 1.25 | 370.8 | 2.67 / 3.07 / 3.32 | 1.27 / 1.63 / 1.65 | 540 | 1480 |
| Large formation | 1000 | 1000 | 2 | 141.5 | 7.01 / 7.78 / 8.50 | 5.98 / 6.66 / 7.00 | 676 | 1740 |
| Same, clips off | 1000 | 0 | 2 | 144.2 | 6.89 / 7.66 / 9.57 | 6.04 / 6.49 / 6.66 | 665 | 1911 |

Each fresh process measures from renderer setup until all model hierarchies
are instantiated, then discards 60 warmup frames and samples 180 real frame
intervals. Load includes device initialization and excludes pipeline warmup.
GPU timestamps bracket the render graph, excluding presentation. The
asynchronous reader collected 167–180 distinct GPU samples per scene.
Percentiles use nearest ranks. RAM is the process working set sampled every
20 ms, excluding dedicated VRAM. Caches, power limits and background loads
can affect these short runs.

With Bevy's default shadow cascades the animated stress case ran at 103.2 FPS,
with 9.48 ms median GPU time, a 10.66 ms p95 frame interval and 762 MiB peak
sampled working set. Disabling clips only yielded 102.8 FPS. The orthographic
camera stays 40 tiles away, so one cascade covering depths 12 to 64 suffices.
That change reduced median GPU time by 37% without disabling animations.
The measured stress case cleared the 60 FPS target. Full gameplay at that unit
count, other hardware and sustained thermal performance remain unmeasured.
