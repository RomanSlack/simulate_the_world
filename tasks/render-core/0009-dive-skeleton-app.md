---
id: render-core-0009
layer: render-core
title: Dive skeleton app, one window, real terrain plus sky plus sun, flyable from orbit to the valley floor
status: done
owner: claude-agent-skeleton1
branch: render-core/0009-dive-skeleton
claimed_at: 2026-12-11
depends: [terrain-0002, terrain-0005]
metric: dive/frame_ms_p99 on the golden path (reference machine), layers present in the frame
---

## Goal

The strategy in README and LAYERS.md is "get every layer The Dive needs to M2 first (crude but complete, in the engine), then climb". Today no layer is M2: the work lives in standalone spike binaries. Build the place they plug into: an app crate (`apps/stw`, crate `stw-app`) that opens a window and runs ONE frame graph (render-core) with the shipped layers through their published contracts:

- flight-camera: interactive flight (keyboard/mouse) and playback of `bench/paths/dive-orbit-to-valley.path.toml`;
- terrain: the real Wasatch on the cube-sphere (stw-terrain, ETOPO, GLO-30, lidar);
- atmosphere: sky pass (and aerial perspective once atmosphere-0005 lands);
- celestial: sun direction and radiance for a chosen UTC time;
- camera-optics: exposure;
- a frame-time overlay (CPU and GPU ms per pass group, FPS).

Crude is fine (flat-shaded terrain with a placeholder albedo, sun plus sky ambient). What matters: it runs live, every layer's slot exists in the frame graph with its budget, and anything missing is a visible named placeholder.

## Acceptance

1. `cargo run --release -p stw-app` opens a window on the reference machine and flies the golden path orbit to valley floor with no holes and no crash; interactive mode works.
2. Per-pass-group GPU timings and frame p50/p99 over the golden path recorded (reference machine, short run, under the exclusive gpu-lock), plus the L40S headless number if the app has a headless mode.
3. Known bottlenecks named with numbers (terrain CPU selection is expected to dominate until terrain-0003 lands; integrate its GPU selection as soon as it merges).
4. A screen recording or path playback video in the gallery.
5. README for the app: what each layer contributes, which slots are placeholders, how a spike gets ported in.

## Lead decisions (2026-12-11)

- Merged as the integration point for every layer, although the Dive frame gate fails (p99 15.9 ms, CPU terrain selection and preparation). It adds no regression to existing gated paths; it is the measurement that the gate will run on.
- Next, in order: integrate terrain-0003 when it merges; fix the golden path (planet = wgs84, ground-level target, landing site from ecology-0003 graminoid communities); contract requests 1 to 4 become tasks for terrain, materials, lighting-gi.

- Bug found by the lead (2026-12-11): on path dive-orbit-to-summit the near ground disappears when the camera is within about 0.7 m of the surface (you see through the summit to the far slopes and sky). Likely near-plane or finest-LOD residency; reproduce with `--path bench/paths/dive-orbit-to-summit.path.toml --headless --shots 4600,4700`.
