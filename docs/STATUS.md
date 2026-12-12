# Status (2026-12-11)

> **Start here (2026-12-12 handoff):** read `docs/HANDOFF-2026-12-12.md` before anything else. It maps all open work, the `wip/` branches, the RunPod pod and what is at risk if it is erased. **Do not start a swarm or any hill climb on arrival:** read, report back to the owner and wait for the specific hill-climb target they will give next. This page is older (2026-12-11) and partly out of date.

A one-page snapshot for whoever picks this up next, human or agent. Details live in the layer READMEs, task files and `journal/2026-12-11.md`.

## The live engine

`apps/stw` is the Dive: one window, one frame graph, real data, from 10,000 km to the ground.

```sh
CARGO_BUILD_JOBS=4 nice -n 19 cargo build --release -p stw-app
target/release/stw                        # plays the golden dive on loop; Tab to fly
target/release/stw --utc 2026-10-02T00:30 # low sun: mountain shadows, then night (G) for stars
target/release/stw --clouds               # clouds (over budget, off by default)
target/release/stw --micro --path dive-orbit-to-summit   # ground detail (over budget, off by default)
```

Keys: Tab fly/playback, WASD move, E/Q up/down, mouse drag look, wheel speed, T/G sun time, L terrain levels, H HUD, Space pause, Esc quit. Window runs at vsync with an interpolated camera.

What is in it, with cost on the RTX 4070 SUPER (HUD timings, desktop in use; budget in brackets):

| Piece | Layer | GPU p99 | Status |
|---|---|---|---|
| Real terrain (GLO-30, 1 m lidar), GPU selection, crack-free morph, whole globe | terrain | 0.5 to 0.7 ms (1.2) | in, within budget |
| Measured land colour (MODIS NBAR + NLCD + ecology), regional albedo to the sky | terrain | +0.07 ms | in |
| Sky, black space, limb, aerial perspective, sun and sky light | atmosphere | about 0.7 to 1.0 ms (0.5) | in, over budget above 100 km |
| Sun and Moon discs, stars, Milky Way (stars in the research profile only) | celestial | 0.03 ms (0.08) | in |
| Exposure (space-aware meter), camera response | camera-optics | 0.3 ms (0.4) | in |
| Mountain shadows (horizon pages + contact) | lighting-gi | sun 0.3 to 0.4 (0.8); horizon page builds up to 1 to 3 ms (0.1) | in, horizon over budget |
| Clouds (baked density clipmap) | clouds | about 2.9 ms (1.5 / 0.6) | `--clouds`, off |
| Ground detail, talus to sand, prefiltered sub-pixel grains, grid traversal | terrain-micro | about 8 ms before traversal; 2.6 ms on L40S after (1.5) | `--micro`, off |

Whole frame on the golden path (HUD): p50 1.4 ms, p99 2.4 ms without the flags. First exclusive bench runs on the engine (bench-0012): GPU p99 2.9 ms on the Dive, but the CPU half is 22 ms p99 (terrain residency, terrain-0014), so the 10 ms gate fails on the CPU. Details: bench/README.md "The Dive engine under the bench".

Maturity: render-core, core-coords, planet-shape, terrain, celestial, camera-optics, flight-camera are M2. Everything else is M1 or below ([LAYERS.md](../LAYERS.md)).

## Known bugs and open problems

- Colours look washed out near the ground: no vegetation, no water surface, a generic camera response with no toe (camera-optics-0003 matches a real camera; needs reference RAW photos).
- Blue water-shaded quadrilateral on land seen from about 1,700 km (terrain-0012, predates today's fixes).
- `stw-atmosphere` `tests/aerial.rs` crashes (SIGSEGV) in about 1 of 3 runs with parallel test threads; passes serially (atmosphere-0012).
- Rocks in `--micro` are flat single-colour facets with sharp polygon edges; the owner called this out (terrain-micro-0005).
- Nothing below the ground detail exists in the engine yet: no grass, shrubs, trees, water surface. The trees-conifer, S12c stand table and S10/S8 spikes are standalone.

## Hill-climb candidates (one metric each)

| Target | Metric, today vs goal | Task |
|---|---|---|
| Clouds on by default | clouds p99 on the 4070 SUPER: 3.4 ms vs 1.5 above 1 km, 2.1 vs 0.6 below (best variant 1.9 / 1.1, quality unmeasured) | clouds-0011 (open, next steps listed) |
| Ground detail on by default | terrain_micro p99 below 10 m: L40S 4.92 to 2.61 ms after grid traversal (4070 not yet measured, was 12.0) vs 1.5; grazing bias +7 to +18 luma levels vs 2 | terrain-micro-0004 (open, next steps listed) |
| Horizon pages within budget | lighting.horizon p99 ~1 ms vs 0.1 on main; branch `lighting-gi/0009-horizon-sweep` reaches 0.088 ms on the L40S and removes stair-steps but shows a shadow seam while pages fill (not merged) | lighting-gi-0009 (open) |
| Atmosphere within budget | atmosphere group 0.7 ms median above 100 km vs 0.5 on the 4070 | (new) |
| First vegetation in the Dive | trees at 30 m to 1 km: S12c stand table is about 10x over its 1.5 ms slice | S12d / trees-conifer |
| No flat surfaces (owner rule, AGENTS.md rule 9) | procedural surface detail via a virtual texture cache: lookup + bake within 0.8 ms, pop gate held | ADR 0018 (Proposed), materials-0001, materials-0002 |
| AI and RTX hardware for more realism from less (owner direction) | first spike: clouds rendered cheap and reconstructed by a small network, measured against the clouds budget | docs/research/08-ai-and-hardware-acceleration-direction.md, tasks/ai/0001 to 0003 |
| Photoreal colour | camera response matched to real photos, then A/B against reference photos | camera-optics-0003 |
| The gate | First engine scorecards (bench-0012, 4070 SUPER, desktop in use): Dive GPU p99 2.9 ms default, 5.2 with `--clouds`, 11.8 with `--micro` vs 10; **CPU p99 22 to 30 ms vs 10** (terrain residency spikes, terrain-0014). Valley View `valley-walk` GPU p99 3.5 ms (5.0 with clouds) vs 41.7, CPU p99 33 to 51 ms. No run valid yet (`gpu_starved` from the CPU spikes, `cpu_loaded`). CI green: `.github/workflows/ci.yml` | terrain-0014, bench |

## Lead tooling (outside the repo)

- `/data/stw/lead-merge.sh <branch>`: merge with union for journal/gallery index, theirs for task files, workspace members fixed; then check conflict markers yourself.
- `/data/stw/pod-clean.sh agent-<id>`: drop a finished agent's pod build and worktree dirs.
- `/data/stw/lead-merge-queue.md`: notes for the merging lead.
- `tools/remote <cmd>`: run on the L40S pod (`/data/stw/runpod/ssh_config`, host `stw-pod`); the owner pays per hour, stop it when idle. Stopped 2026-12-11 evening (pod 9ipq8d8qwtt62c, /workspace kept); after a start run `/workspace/bootstrap.sh`.
- `tools/dashboard.py` (systemd user service `stw-dashboard`, port 8787): tasks, layers, gallery, pod status for the owner.

## How we work now (learned today)

- **Showcase footage comes from the live engine only.** Offline renders are labelled evaluation references (AGENTS.md, Gallery).
- **Before any merge that can change the Dive, render live-app stills along the whole golden path and look at them, and run `layers/atmosphere/tools/orbit_shots_check.py --stw target/release/stw DIR`.** Layer tests passed for atmosphere-0006 and the app still went white.
- One agent owns `apps/stw` edits at a time, or each agent keeps its app diff minimal and rebases.
- Slang loops with `continue` (and possibly `break`) hang the L40S; avoid them.
- After copying a cargo target dir, touch changed `.slang` files: cargo silently skipped shader recompiles twice.
- Pod disk (100 GB) fills from per-agent target dirs: run `/data/stw/pod-clean.sh agent-<id>` after each merge.
- The owner's windowed `stw` is exempt from the renice in `/data/stw/throttle.sh`; headless runs are not.
- Timing: exclusive `tools/gpu-lock` with nvidia-smi clock logging; label L40S vs 4070 SUPER; say whether the desktop was in use.
