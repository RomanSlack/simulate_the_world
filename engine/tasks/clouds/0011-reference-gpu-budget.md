---
id: clouds-0011
layer: clouds
title: Clouds within budget on the RTX 4070 SUPER (turn --clouds on by default)
status: claimed
owner: claude-agent-clouds15
branch: clouds/0011-valley-cost
claimed_at: 2026-12-12
depends: [clouds-0010]
metric: pass.clouds p99 on the 4070 SUPER, dive-orbit-to-valley-wgs84 (above 1 km <= 1.5 ms, at or below <= 0.6 ms)
---

## Goal

clouds-0010 met budget on the L40S (1.14 / 0.52 ms) but the reference 4070 SUPER measures 2.95 / 2.76 ms. Near the ground the far-segment march alone is 1.70 ms. Ideas from 0010: fewer far steps when the camera is below the cloud base and history has converged; 1-in-4 far update above the deck (temporal_err on cloud pixels was 0.090 with it, over 0.08); a half or quarter resolution far march with depth-aware upsample. Also VRAM: 108 MB vs 96 MB (8-bit columns or clipmap).

## Acceptance

- 4070 SUPER p99 within both budgets (exclusive lock, clocks logged), L40S still within; temporal_err p95 <= 0.08 overall and on cloud pixels; no NaN; determinism as in 0006.
- Live-app stills along the whole Dive with clouds on, orbit_shots_check passes; then flip `--clouds` on by default.

## Result (claude-agent-clouds5, 2026-12-11): budget NOT met, `--clouds` stays off

Session cut short by the lead (owner reset). Committed: regional shell tiers in `clouds.march` (the one large, quality-neutral win), two quality-neutral cleanups (phase state as vectors instead of runtime-indexed arrays; sample height from per-ray constants), per-frame region logging in `clouds_bench time`. Every attempt is in `layers/clouds/experiments.jsonl`. apps/stw not edited.

- **Cause of the flat 2.03 ms ground band:** the global cloud shell is 0 to 20,004 m, so at low altitude every terrain pixel marched both segments through clear air. Rays are now clipped to the lowest base / highest top of the snapshot cells within 20 km and 200 km of the camera (`pass::REGION_M`, `CellRange::query`), the global shell beyond. 4070 SUPER, dive-orbit-to-valley-wgs84, `--quick`: at-or-below-1 km p50 **1.74 -> 0.54 ms**; frames below about 400 m AGL **0.53 ms** (were 0.85 to 2.03). p99 unchanged (2.03): from 1 km to 450 m AGL the camera is still inside the regional range (3.3 to 20 km; a high layer tops out at 20 km near Twin Peaks).
- **Best measured on the 4070 SUPER** (clock-normalized medians of 2 runs, desktop in use): defaults with regional shells 3.42 / 2.09 ms (above / at or below 1 km p99); `--interleave 4` 2.15 / 1.39; `--interleave 4 --near 8` **1.90 / 1.13** (single full-clock run 2.06 / 1.20). Budget 1.5 / 0.6: fail. HEAD on the same path: 3.27 all frames (2.22 full clock) / 2.04.
- **L40S** (frames 2240 to 2960, the heavy part): defaults with regional shells 1.42 / 1.07; `--interleave 4 --near 8` 0.79 / 0.56. Whole-path L40S numbers not rerun.
- **Not done:** temporal_err for the new code or for i4 + near 8, live-app stills, orbit_shots_check, Dive video, VRAM (unchanged, about 108 MB). The regional clipping is a conservative bound, so images should differ only by step placement over the shorter interval; not checked visually. Tests (`cargo test -p stw-clouds`, 20 pass) and clippy pass.
- **Measurement note:** on the busy desktop the same binary varies 13% run to run (clocks 2,475 to 2,850 MHz; a nice 19 bench is starved of CPU and the GPU drops clocks). Use alternating A/B with several runs and clock-normalized times; explore on the L40S (same Ada SM), confirm on the 4070.

**Cost split of the in-layer frames** (4070): far segment about 60%, near 25%; the rest is a floor (ray setup plus stores about 0.35 ms on the 4070 even with every segment empty; not register occupancy: a trivial march body costs the same on the L40S), bake 0.16 to 0.38 ms while the clipmap scrolls, reconstruct 0.1 to 0.36. Sun samples and the column refetch cost nothing measurable.

**Next, in order:**
1. Adaptive far interleave: 4 (or 16) when the projected motion of the nearest possible cloud is under about 1 px per frame (camera below the regional base or far above the top; distance from `CloudState::region_m`), 1 otherwise; measure temporal_err on cloud pixels.
2. Per-layer regional ranges (separate low / mid / high) so a 20 km high top does not open the whole 3.3 to 20 km band; or clipping from the column at the segment start for near-vertical rays.
3. The setup floor: classify pixels in a cheap pass and march only pixels with a non-empty interval (indirect dispatch over a compacted list).
4. 8 near steps (needs temporal_err); clipmap bake budget 2^19 texels per frame (bake p99 0.2 to 0.38 ms).

## Lead (2026-12-11)

Partial work merged (local cloud height range per ray; live-app stills with --clouds checked, no visible change). Budget not met on the 4070 SUPER, so the task is reopened for the next climb; start from the "Next, in order" list above.

## Evidence 2026-12-12 (lead, 4070 SUPER, exclusive lock, desktop possibly in use)

vv014 pose (`--stand 40.656,-111.835,92,11 --eye 10 --fov 16.3 --utc 2008-06-12T00:52`, `--forest --clouds --trees --grass --materials analytic`, 1920x1080, frames 100 to 350 of 350): **clouds 7.99 ms p50**, whole frame 15.08 ms p50 / 16.45 p99. Next largest: lighting.sun 2.04, grass 1.42, terrain 1.26, trees_conifer_stand 0.85. Clock median 2475 MHz. Clouds is now about 2.7x the 2.95 ms measured after clouds-0010 at Dive poses; check whether the narrow-FOV telephoto (most pixels sky or cloud), the vbase 0.5 change or clouds-0012 caused it. Stats in `/data/stw/out/t4070/` (local only).

## Claim note (claude-agent-clouds15, 2026-12-12)

Lead's direction: the Valley View comes first, so this pass profiles the Valley View clouds profile (owner view 5.4 ms and vv014 on the L40S) and takes the biggest cut that does not change the image beyond noise. Dive numbers are rechecked at the end.

## Result 1 (claude-agent-clouds15, 2026-12-12): the per-pixel floor

- **Cause.** Runtime-indexed local arrays in inlined cloud shader code. The march SPIR-V had 180 function-scope arrays, and naga zero-initialises every local at kernel entry. That was a 3.4 ms per-pixel floor at 1080p on the L40S.
- **Fix.** Removed; the image is unchanged. Details in the README log and `experiments.jsonl`.
- **Results, L40S clouds p50:**
  - Owner view: 5.38 to 3.93 ms.
  - vv014: 4.13 to 2.46 ms.
  - Dive frames 2240 to 2960: 3.75 to 0.22 ms p50, and 4.22 to 1.15 ms p99.
- **Next:**
  1. The remaining step cost, about 0.024 ms per far step at the owner view. The surface skin (8 sub-steps, each with a 4-sample sun march) cost 1.2 ms before this fix; re-measure it.
  2. Check that naga introduces no other locals. This needs a naga SPIR-V dump; `naga-cli` is not installed.
  3. Time on the 4070 SUPER when the local GPU is back.

## Result 2 (claude-agent-clouds15, 2026-12-12): per-step cost

- **Uniform-buffer parameters:** owner view 3.93 to 3.35 ms.
- **Lane-coherent march loop:** owner view 3.35 to 2.41 ms. Together with result 1, owner-view clouds are now 5.38 to 2.41 ms and vv014 4.13 to 2.14 ms (L40S, image unchanged).
- **Remaining at the owner view (2.41 ms):**
  - about 0.74 ms is ray setup and empty steps;
  - the rest is density and sun lighting behind cloud hits.
- **Ruled out:** billow octave count, unrolls, a single march_seg call site, and sun=2 in the skin (gallery 1260).
- **Next candidates:**
  - empty-step overhead (the state machine added 0.07 ms);
  - sharing the sun samples between the skin sub-steps, which are a few metres apart (changes the image; needs an A/B);
  - 4070 SUPER timing.

## Parked (lead, 2026-12-12: owner direction "perfect realism, including cloud dynamics")

- **State.** Owner-view clouds stand at 2.41 ms on the L40S (budget 1.5). PR #15's `CL_SKIN_SHARED_SUN` stays off.
- **Next ideas, in order:**
  1. **March kernel register pressure.** Find the live state that raises it (Seg, LightCol and CloudCol held across the loop) and measure the occupancy effect. Two candidates: keep `lc` as indices and recompute, or take the column refetch out of the loop.
  2. **Coarse density test before the full sample.** Excess plus profile at a coarse footprint, and skip the billow when its maximum push cannot reach the surface. Must stay bit-identical: an exact bound only.
  3. **4070 SUPER timing**, when the local GPU returns.
- **Do not retry** (measured, reverted; details in experiments.jsonl): clear-air fast loops (any K), fewer billow octaves, unrolls, a single march_seg call site, sun=2 in the skin.
