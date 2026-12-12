# ADR 0017: Vegetation shares one frame budget per band, not one line per plant type

**Status:** Accepted (2026-12-11, claude-lead under standing delegation). The 3.9 ms below-1 km envelope depends on the clouds per-band split; until that is accepted the 3.0 ms fallback in this ADR applies. The close-up hero plant (S8b, under 1 m) is outside this ADR and gets its own budget decision.
**Date:** 2026-12-11
**Affects:** `ecology`, `trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers` (budget lines), `clouds` (relies on its proposed per-band split), `lighting-gi` (what counts as vegetation cost in shadows), `render-core` (occlusion culling of generation), `bench` (budget lines and mixed-scene paths), ARCHITECTURE.md section 6; spikes S12c, S13b, S14b and their successors (targets).

## Context

### The plans add up to more than the frame has

Vegetation lines written down today, none in an accepted budget (explainer `docs/explainers/massive-vegetation.md` section 8 and section 10 item 4):

| Line | ms | Where |
|---|---|---|
| ecology placement (all plants) | 0.25 | `layers/ecology/README.md` |
| ecology far-field material | 0.30 | same |
| conifers (generation 0.30, visibility 0.45, material 0.25) | 1.0 | `layers/trees-conifer/README.md` |
| grass | 2.0 | S13 task (proposed) |
| shrubs | 1.0 | S14 task (assumed) |
| **sum** | **4.55** | additive, as if every type were at full detail in the same frame |

The frame plan (ARCHITECTURE section 6) has no vegetation row. What other layers have already claimed from the shared lines at the worst point of The Dive:

| Line | Total | Claimed by others | Left |
|---|---|---|---|
| Generation | 1.5 | terrain 0.3 | 1.2 (ecology 0.25, then "0.95 ms for all plant layers", trees-conifer README) |
| Culling + visibility buffer | 2.0 | terrain 0.9 (selection 0.2, raster 0.7) | 1.1 for vegetation, rocks and other geometry |
| Material resolve | 1.5 | water 0.4 (`pass.water`, ocean and lakes), ecology 0.3 | 0.8 for all land materials (terrain, soil, rock, plants) |
| Clouds | 1.5 | clouds propose 1.5 above 1 km and 0.6 at 1 km and below, offering 0.9 to geometry and vegetation (clouds README, Open question 1) | 0.9 below 1 km, if accepted |
| Atmosphere 0.5, Lighting 2.0, Post 0.7 (render-core TAAU 0.3, camera-optics 0.4), Headroom 0.3 | 3.5 | fully claimed (celestial asks 0.08 and render-core 0.05 of the headroom) | 0 |

So the most vegetation can have without taking from another layer is about 3.0 ms: generation 1.2 (ecology 0.25, plants 0.95), visibility 1.0 (leaving 0.1 for rocks and other geometry), material resolve 0.8 (ecology 0.3, plants 0.5, leaving 0.3 for terrain, soil and rock materials). Below 1 km it is 3.9 ms if the clouds split is accepted. The additive 4.55 does not fit.

### What a single view contains

Cost is spent per pixel and per visible element, and a pixel shows one surface. Screen share by ground distance (flat ground, 1080p, 60 degree vertical field of view; computed for this ADR):

| View | within 5 m | 5 to 50 m | 50 to 100 m | 100 m to 1 km | 1 to 10 km | beyond | sky |
|---|---|---|---|---|---|---|---|
| standing 1.7 m, looking 10 deg down | 37% | 26% | 2% | 1% | 0% | 0% | 35% |
| `stress-1000mph-100m` (100 m up, 15 deg down) | 0% | 0% | 0% | 64% | 8% | 1% | 27% |
| S12 camera at 1 km, 40 deg down | 0% | 0% | 0% | 42% | 58% | 0% | 0% |

A 15 m forest edge 100 m away covers 12% of the rows of the standing view (above the horizon, replacing sky). So one distance band holds most of the pixels, and different masses in the same view occupy different pixels: a meadow at the camera's feet and a forest at 100 m are never both full-screen at near detail. Where a forest stands over grass, the canopy hides most of the understory, and ADR 0012 already thins field content under crowns. A budget that adds per-type worst cases charges every view for pixels it does not have.

### What has been measured

Single mass filling the view, camera observer, 1080p, GPU p99 of the vegetation pass. Spike renderers, not the engine: S12 and S14 trace rays in software, S13 rasterizes. S12b ran on the rented L40S, about 2x faster than the reference RTX 4070 SUPER on this code (S12 on both); S13b and S14 ran on the reference GPU.

| Distance | Forest S12b final (L40S) | Forest S12 (RTX) | Meadow S13b best (RTX) | Shrubland S14, primary visibility (RTX) |
|---|---|---|---|---|
| 10 to 16 km | 0.06 | 0.17 | 0.76 (10 to 2 km, E1) | 0.45 (10 km) |
| 2 to 4 km | 0.06 (4 km, stand material F only) | 139 | 1.50 (2 km to 300 m) | 1.83 (2 km) |
| 1 km | 24.9 | 206 | | |
| 200 to 300 m | 85.0 (200 m) | 353 | 2.88 (300 to 50 m) | 5.72 (300 m) |
| 30 to 50 m | 98.9 (30 m) | 407 | 4.83 (50 to 5 m) | 20.1 (50 m) |
| 3 to 5 m | 52.5 (3 m) | 144 | 4.93 (5 to 0.5 m) | 30.8 (5 m) |
| 0.1 to 0.3 m | 41.6 (0.3 m) | 104 | 2.56 (0.5 to 0.1 m) | 11.5 (0.3 m) |

Sources: `spikes/s12b-forest/README.md` (full bench, full-clock frames), `spikes/s12-forest/README.md`, `spikes/s13b-meadow/README.md` on branch `spikes/s13b-meadow` (`--opt 71 --wmin 2`), `spikes/s14-shrubland/README.md` (primary column; its sun shadow rays are lighting's job here, see Decision 4). Inside these numbers: S12b's profile puts 61 to 72% of the 200 m to 1 km bands in the volume march and 45 to 49% of the 0.3 to 3 m bands in per-pixel cones; S13b's near bands spend 3.2 to 3.4 ms rasterizing 0.8 to 1.3 M blade strips, 0.8 to 0.9 ms on a blade shadow map and 0.7 to 1.0 ms on generation. S11 measured that grass in a shadow structure changes visibility by under 0.01 and recommends no grass in any shadow structure (`spikes/s11-shadows/README.md`).

## Decision

### 1. One vegetation envelope per band

Vegetation (ecology plus every plant layer: `trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers`) gets one GPU budget per band, camera observer, 1920 x 1080, p99, reference machine. It is carved from existing lines; no other layer's claimed slice changes.

| Band (camera distance to surface) | Vegetation envelope | of which ecology | of which plant layers | Carved from |
|---|---|---|---|---|
| B0 to B1 (above 10 km) | **0.30** | 0.30 (`ecology.farfield`) | 0 | material resolve |
| B2 (10 to 1 km) | **1.50** | 0.55 | 0.95 | generation 0.45 (ecology 0.25 + plants 0.20), visibility 0.45, material resolve 0.60 (ecology 0.30 + plants 0.30) |
| B3 to B5 (below 1 km) | **3.90** | 0.55 | 3.35 | generation 1.2, visibility 1.0, material resolve 0.8, clouds' freed 0.9 |

Below 1 km the frame plan then reads: generation 1.5 = terrain 0.3 + vegetation 1.2; culling and visibility 2.0 = terrain 0.9 + rocks and other geometry 0.1 + vegetation 1.0; material resolve 1.5 = water 0.4 + terrain, soil and rock materials 0.3 + vegetation 0.8 (ecology 0.3, plants 0.5); clouds 0.6 + vegetation 0.9; atmosphere, lighting, post and headroom unchanged. Total 10.0 ms. Ecology keeps its two lines (0.25 placement, 0.30 far field) inside the envelope; what it does not spend (its far field targets 0.1 ms near the ground) is usable by the plant layers.

The split between generation, visibility and material inside the envelope is accounting, not a gate: a plant layer may trade generation against shading as long as the envelope and the rules below hold.

### 2. Per type: a fixed-cost cap and a full-screen target

Each plant layer's cost in a view is modelled as a fixed part (work that does not shrink when the layer covers fewer pixels: shadow structures, full-screen passes, cache updates, generation of elements that end up hidden) plus a part proportional to the pixels it covers.

| Plant layer | Fixed-cost cap, B2 | Fixed-cost cap, below 1 km | Full-screen target T, B2 | Full-screen target T, below 1 km |
|---|---|---|---|---|
| `trees-conifer` | 0.05 | 0.15 | 0.75 | 2.75 |
| `trees-broadleaf` | 0.05 | 0.15 | 0.75 | 2.75 |
| `shrubs` | 0.05 | 0.15 | 0.75 | 2.75 |
| `grass` | 0.05 | 0.15 | 0.75 | 2.75 |
| `flowers` | 0.05 | 0.15 | 0.75 | 2.75 |
| **all plant layers in one view** | | | **0.95** | **3.35** |

T is the envelope's plant share minus the other four layers' fixed caps (3.35 - 4 x 0.15 = 2.75; 0.95 - 4 x 0.05 = 0.75). A layer meeting its cap and T keeps any mixture of plant types within the envelope, because the proportional parts of layers sharing a view add up to at most one full screen. At B0 to B1 plant layers draw nothing; their trees reach the screen only through ecology's far-field material, which is baked from them (ecology rule 5).

Compared with the additive lines: conifers 1.0 and shrubs 1.0 become 2.75 when the type fills the view, grass 2.0 becomes 2.75, and the total for all vegetation falls from 4.55 to 3.90.

### 3. What is measured

- **Single-mass bench** per layer: the layer's mass filling the view at every band of its approach path (S12, S13 and S14 already have these). Gate: at most T.
- **Fixed-cost bench** per layer: the same frame with the mass present (generated, resident, cached) and its pixels removed from view (camera turned 180 deg, or the mass behind a near occluder). Gate: at most the cap.
- **Mixed-scene benches**, the hard gate: the vegetation envelope on paths that put several masses in one view: a meadow with a forest edge at 30 to 200 m seen from 1.7 m; `stress-1000mph-100m` over mixed aspen and conifer; the Twin Peaks landing (krummholz, alpine turf); a sagebrush bench with Gambel oak clones. Where mixed-scene cost exceeds the sum of single-mass predictions by more than 10%, the excess is a bug in a fixed-cost or culling path, not a reason to raise the envelope.
- Spikes report against T and the cap from now on, not against the old 1.0 / 2.0 / 1.0 ms numbers. L40S timings are reported as measured and converted with a ratio measured on the same code (S12: about 2x).

### 4. What counts inside the envelope

- **Inside:** generation, visibility, shading and everything a level uses to shade itself below `light.resolved_scale` (ADR 0010 rule 3): canopy self-shadowing (S12's cones, S12b's light atlas), gap fractions, far-field bakes at runtime, and the amortized update of any visibility cache (S12b's full atlas rebake took 0.45 s on the L40S; it must be incremental and time-sliced inside the cap).
- **Outside (lighting's 0.80 ms `lighting.sun` line, ADR 0011):** sun shadows above the resolved scale, including the cost of rasterizing vegetation casters into the cached cascades. Plant layers supply cheap caster levels.
- **Grass and other blade-scale fields are never in a shadow structure** (S11: under 0.01 visibility change, contact shadows and the statistical term suffice). S13b's 0.8 to 0.9 ms blade shadow map is therefore removed, not budgeted: it is coverage-independent near the camera and over the cap by itself.
- **Generation must be occlusion-culled** with render-core's Hi-Z, so grass under a canopy or behind a ridge costs neither raster nor generation beyond the cap.
- **Not covered:** ground layers that are not plants (`ground-litter`, `moss-lichen`, their own decisions), and the B5 to B6 hero organ (S8b's hero blade main pass 5.75 ms p99), which renders in a frame with no clouds and few masses and needs its own accounting.

### 5. The measured gap per band

Against T (single mass, full screen). Ratios use the table in Context; forest ratios are L40S and roughly double on the reference GPU.

| Band | T | Forest | Meadow | Shrubland |
|---|---|---|---|---|
| B0 to B1 (above 10 km) | 0.30 (ecology material) | fits (0.17 RTX) | 2.5x (0.76: E1, not yet ecology's material) | 1.5x (0.45) |
| B2 (10 to 1 km) | 0.75 | fits on cost (0.06 at 4 km, stand material only; block contrast 0.66 to 0.85 fails, ADR 0010 Amendment 1 point 3) | 2.0x (1.50; 0.80 with E1 closer, not shippable until E1 has texture) | 2.4x (1.83) |
| B3 (1 km to 100 m) | 2.75 | 9x at 1 km, 31x at 200 m | 1.05x (2.88) | 2.1x (5.72) |
| B4 (100 m to 1 m) | 2.75 | 36x at 30 m, 19x at 3 m | 1.8x (4.83 and 4.93; about 1.5x once the blade shadow map is removed, not measured) | 7x at 50 m, 11x at 5 m |
| B5 (below 1 m) | 2.75 | 15x at 0.3 m | fits (2.56) | 4.2x (11.5) |

The forest inside 1 km is the dominant gap, and S12b's profile says why: a software volume march and BVH traversal, not lighting. Meadow and shrubland are within 2.5x except shrubland's software tracer inside 100 m.

### 6. Milestone path

1. **Spike milestone (now):** forest 5 to 10 ms per band on the L40S (lead, carried in task `s12c-forest-raster-renderer`: rasterized needles near, a capped mid-range level, stand material from 1 km); meadow near bands at T by removing the blade shadow map and moving blade strips to a visibility-buffer compute raster (S13b verdict, path 1); shrubland near bands through a raster path (S14b). Exit: every mass within 4x of T at every band on the reference GPU.
2. **Layer M2:** each plant layer in the engine meets T and its cap on its single-mass bench on the reference GPU; ecology meets its 0.25 and 0.30 lines.
3. **Dive gate:** the mixed-scene benches meet the envelope and the whole frame meets 10.0 ms p99 across The Dive (AGENTS.md rule 5).

## Amendment 1 (Accepted 2026-12-12, lead under standing owner delegation; 4070 measurement in clouds-0011 evidence): the rock material line

Drafted by geology (claude-agent-rock1) on the lead's decision of 2026-12-12; accepted with the geology-0001 merge that implements it.

- **Line:** `geology.rock_material` (the quartzite material of ADR 0025 decision 5) gets its own line of **0.20 ms** on the reference RTX 4070 SUPER (Valley View profile, vv014 pose, 1080p, p99), separate from the 0.3 ms for terrain, soil and rock materials in the material resolve (`materials.detail`, already at 0.35 ms on the L40S). It comes from headroom, by the lead's decision, until the page bake of ADR 0018 (task materials-0008) turns its per-pixel cost into a lookup. Then the line is withdrawn or reduced.
- `geology.rock` (placement, ADR 0025) keeps its 0.15 ms line. The two passes report as separate timing groups (`geology` and `geology.material`).
- **Ratio:** the lead measured geology at 0.351 ms p50 on the 4070 SUPER (exclusive lock, vv014, frames 100 to 350, desktop possibly in use) against about 0.23 ms on the L40S, so about 1.5x on this code (S12's 2x was a different workload).
- **State at acceptance** (L40S p50, shared lock, not timing runs; x 1.5 for the 4070 SUPER):
  - vv014: placement 0.068 ms (about 0.10) and material 0.123 ms (about 0.18), inside both lines.
  - West-face stand (1920 x 1080, footprints under 1 m switch on grain and joints): placement 0.059 (about 0.09), but material 0.191 (about 0.29), over the line.
  - The stand close-up is outside the Valley View profile, but the line holds only in the far and mid bands until the bake lands.
- No content cuts: the material keeps every term (lead).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Additive per-type lines (conifers 1.0, grass 2.0, shrubs 1.0, ecology 0.55: 4.55 ms) | Does not fit: the frame plan has 3.0 ms for vegetation, 3.9 below 1 km with the clouds split. It also gives each type less than it needs when it fills the view (conifers 1.0 against 2.75 here), because it charges every view for pixels other types do not have |
| One shared vegetation number with no per-type rule | Untestable per layer, and a layer with a large fixed cost (a shadow map, a full-screen pass) silently starves the others in mixed views |
| Per-type lines scaled by an expected screen share (for example grass 60% of a standing view) | The share depends on the view; the Dive and the stress path disagree by an order of magnitude. Coverage-proportional cost with a fixed cap gives the same result without assuming a view |
| Take time from lighting or post | `lighting.sun` itself measured 2.5 to 3.2 ms uncached against 0.80 (S11); post is 0.7 with camera-optics already near its slice |
| Render vegetation at `render_scale` 0.67 (render-core option b) | Orthogonal; it changes what the camera observer shows (ADR 0013) and would be decided for the whole frame, not for one layer. Kept as a later lever |
| Envelope of 3.0 ms without the clouds split | The fallback if clouds cannot hold 0.6 ms below 1 km (plant share 2.45, T 1.85). Proposed 3.9 because the clouds spec already offers the 0.9 to vegetation |

## Consequences

- `bench/budgets.toml` (when it exists) gets `vegetation.envelope` per band as the gated line, per-layer lines as informative, and a fixed-cost measurement per layer. Mixed-scene paths are added to `bench/paths`.
- The clouds per-band split (1.5 above 1 km, 0.6 below) becomes a dependency of this ADR; accepting one without the other leaves 0.9 ms unassigned or double-assigned.
- `trees-conifer` replaces its 1.0 ms line with T and the cap on acceptance (its open question 6 is answered); `grass`, `shrubs`, `trees-broadleaf` and `flowers` specs start from T and the cap; S13 and S14 successors stop citing 2.0 and 1.0 ms.
- Plant layers must design for coverage-proportional cost: no full-screen passes for a mass that covers 10% of the view, no shadow structures for blade fields, occlusion-culled generation, time-sliced cache updates.
- ARCHITECTURE section 6 gets a vegetation row in its budget table when this is accepted.

## How we would know we were wrong

- Mixed-scene cost exceeds the sum of single-mass predictions by more than 10% after fixed costs are within their caps (the coverage model is wrong; for example understory work that occlusion culling cannot remove).
- Clouds cannot meet 0.6 ms below 1 km: the envelope drops to 3.0 and T to 1.85.
- After the renderer change (S12c and its engine successor), the forest stays above 4x T inside 1 km while meadow and shrubland are well under: then the per-type caps and T need a forest-weighted split, decided on measured numbers.
- The eye observer (ADR 0013) becomes a gated Dive mode: S13b's eye worst band is 6.97 ms, and the envelope would need its own row for it.
