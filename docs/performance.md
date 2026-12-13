# M7 performance measurements

Windows 11 Pro x86-64, i7-13700H, 64 GiB, RTX 4060 Laptop GPU on Vulkan,
NVIDIA 610.74, locked Cargo release build. The integrated Iris Xe was not used.
Run from the repository root in PowerShell 7 with a 1080p or larger display.

~~~powershell
cargo build --locked --release --workspace
./scripts/benchmark.ps1
~~~

## Simulation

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

## Rendering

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
