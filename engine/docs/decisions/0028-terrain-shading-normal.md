# ADR 0028: terrain publishes its shading normal (`terrain.normal`)

Status: Accepted (lead, standing owner delegation, 2026-12-12)
**Date:** 2026-12-12
**Affects:** terrain (new output), apps/stw `app.surface_resolve`, terrain-micro, materials

## Context

rock1 (geology-0001) saw flat faceted triangles at `dive-orbit-to-summit` frame 5300, with the camera 2 cm above the summit rock (rule 9). terrain-0025 traced them:

- Terrain stops refining at level 32 by design (2.3 mm cells; README, scale bands). At 2 cm those faces are about 100 px across.
- Terrain lights `terrain.color` with its interpolated vertex normal, which is smooth across faces.
- Everything downstream rebuilds a normal from `vis.depth`:
  - the app's resolve uses the 1 px face normal (`cross(ddx p, ddy p)`) and divides terrain's shade by the shade at that normal to get the albedo back;
  - terrain-micro uses a base plane from depth differences at plus and minus r px (r at most 64);
  - materials uses a 1 px one-sided depth normal.
- At level 32 the mesh faces differ from the shading normal by up to about 0.1 rad (debug map, gallery 971).
- So terrain's shade divided by the shade at the face normal, times a shade at micro's 64 px base plane, printed every face onto the 1 m block the camera stands on. Shaded triangles with soft creases, plus a dotted seam line along a cluster edge.
- With micro off and materials on, the depth normals of materials and resolve cancelled, so the facets mostly hid.

Hypotheses 1 and 3 of the task are not the cause:
- terrain-micro does displace and shade at that footprint (debug colouring: the surface is an octave 0 to 2 block).
- The level-32 cap is the designed handoff to terrain-micro.

## Decision

1. Terrain's forward pass writes a second target, `terrain.normal`:
   - format `Rgb10a2Unorm`, about 0.1 deg steps (`Rgba16Float` cost more, see Consequences);
   - xyz: 0.5 + 0.5 n, n the unit normal `terrain.color` was lit with, in ECEF axes;
   - w: 1;
   - sky: (0, 0, 0, 0).
2. Consumers that recover albedo from terrain's shade, or tilt detail off the ground, use that normal as the base instead of a depth normal. Where w < 0.5 they fall back to the depth normal.
   - **App resolve:** divides by the shade at `terrain.normal`, and uses it in the no-detail path.
   - **terrain-micro:** rays still use the wide base plane `nb` (it must be continuous between neighbouring pixels). The published shading normal becomes `normalize(n_terrain + n_detail - nb)`: the detail's tilt from `nb`, applied to the normal terrain shaded with.
   - **materials:** the detail's base normal is `terrain.normal` (or micro's normal when micro drew a grain).
3. The depth normal stays for what it is good at: silhouettes, the floor on the resolve's divisor, and the conifer stand's gap lighting ratio.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Terrain refines below level 32 | The handoff is by design. Faces would still be visible, only smaller, and the vertex budget grows 4x per level. |
| micro's base plane at the 1 px face normal | Tried (experiment 2 in terrain's experiments.jsonl). Shading tilted off the face normal shows every face as a sharp, flat triangle: worse. |
| Wider depth kernel (over 100 px) for every consumer | Costs 4 extra far loads per consumer. Still kinked at face edges. Never equals the normal terrain shaded with, so the albedo division stays wrong. |
| Send terrain through `vis.buffer` and rebuild the normal from the triangle id | The right end state (app README contract request), but a much larger change. `terrain.normal` is what that path would publish anyway. |

## Consequences

- **Memory and bandwidth:** one more 1080p `Rgb10a2Unorm` target, 8.3 MB VRAM. The forward pass writes 4 more bytes per pixel.
- **Measured cost** (L40S, 1080p, `dive-orbit-to-summit` 3400 to 5300, A/B interleaved x3, exclusive lock, clocks 2,475 to 2,520 MHz):
  - terrain group: +0.013 ms p50;
  - frame plain: +0.013 ms p50 and p99;
  - frame with `--micro --materials analytic`: +0.029 ms p50, +0.024 ms p99;
  - `Rgba16Float` cost +0.021 ms in the terrain group;
  - 4070 SUPER not measured.
- **New dependencies:** terrain-micro, materials and the app read `terrain.normal`. Any graph that runs those passes must import it. terrain-micro's harness shares the terrain graph's texture.
- **Contract change (terrain-micro):** `terrain_micro.surface` keeps its meaning, "the shading normal". It now sits on terrain's shading normal, not on the depth base plane.
- **Remaining issue:** a block's top still follows terrain's own normal under it, which is smooth relief at centimetre scale. A 1 m block should be rigid. A base plane at block scale needs terrain's normal prefiltered over about 0.5 m, which neither depth nor this target gives. Noted in terrain-micro's open questions.

## How we would know we were wrong

- Faceting or seams return at close range with `--micro` or `--materials` (frames 5000 to 5300 of `dive-orbit-to-summit`).
- Or the target costs more than 0.1 ms p99 at 1080p on the 4070 SUPER.
