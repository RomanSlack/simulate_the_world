# ADR 0167: Oak and maple brush as clones with a canopy surface

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** shrubs. Alternative to the crown walk of ADR 0095 and the far mounds of ADR 0122 for oak and maple only

## Context

Photos of the foothills (`refs/olympus/ascent-05`, `ascent-13`, vv014) show one lumpy canopy of touching crowns, knee high to about 4 m, in patches of one tone and height with dry grass between them. The first method draws hashed spheroid crowns over a noise threshold. A crown there knows nothing of its thicket, so the canopy reads as an even crumb of equal balls, and past about 1.5 px per crown it becomes noise shading on the terrain.

Gambel oak grows as clones: stems of one rhizome system, 7 to 18 m across and denser than 1.6 stems per square metre inside (Chalmers et al. 2015, as cited in the layer README).

## Decision

1. **The canopy top is one height field over the ground, defined at every point of space.** Clone seeds sit on a 24 m integer lattice with additive weights (an Apollonius diagram). The margin m of a point is its distance to the border with the next clone, less a lane of 0.1 to 0.9 m. Its canopy has a leafy wall at the border and levels out inside: 0.55 of the clone height at 0.5 m, 0.74 at 1.5 m, 0.82 at 3.5 m, 0.9 at 6 m. That is the measured edge profile of 7.4 km2 of NEON 1 m canopy height (`docs/research/species/gambel-oak.md` on swarm/sp-gambel-oak). The first idea, a dome that is knee high at the rim, does not fit those data. The terrain cuts this 3D pattern, so no projection, map or camera enters.
2. **Crowns** come from a 2 m lattice (radius to 1.4 m, cut smaller by the ground). Each reads the margin at its own jittered place, so borders fray into single shrubs.
3. **One height, brightness and tone per clone.** Heights follow the lidar's class shares of the cell through their quantile function, so nothing jumps where the shares change.
4. **Growth.** Where the cover (shifted by drainage and aspect) falls below a clone's own hash, the clone shrinks toward its seed. It never switches off.
5. **Drawing** (`STW_CLONES=1`, off by default). A march along the view ray, then a seven-step march to the sun with Beer's law. Within 110 to 160 m the same crowns are leaves (`shrubs.near`).
6. **Past the crowns** (footprint 0.55 to 1.15 m) the domes stay geometry and the light of their crowns comes from a table of the traced split into sunlit crown, shaded crown, sunlit ground and shaded ground. These are the four components of Li and Strahler (1992, "Geometric-optical bidirectional reflectance modeling of the discrete crown vegetation canopy: effect of crown shape and mutual shadowing", IEEE TGRS 30(2), 276-292). We trace our own crown shape instead of using their spheroid overlap formula. When a clone is under about 2 px the table's whole-stand rows take over.

## How it is checked

`clones::tests` on the CPU: `the_far_mean_is_the_near_mean` compares the traced crowns with both far forms at sun heights of 20, 40 and 65 degrees and two azimuths (limit 5%); `clones_hold_their_share`; `neighbours_agree_on_the_canopy`; `shader_constants_match`.

## Consequences

- The table (`src/clone_split.txt`) must be rebuilt with `examples/clone_split.rs` when a shape constant changes. The first test fails if it is stale.
- The canopy does not rise above the terrain's own skyline.

## What is known and what is not

Known, from the CPU twin: far mean over near mean 0.983 to 1.042 at the three sun heights (share 0.65, one view height). Full growth holds 0.85 of the ground, too open. Not known: what it looks like, what it costs (up to 38 canopy samples a pixel), whether naga accepts the shader, whether the change at 110 to 160 m and at 0.55 to 1.15 m a pixel is visible. Measured oak clones cover about 110 m2 and these pieces about 395 m2 (swarm/port-brush), so a 12 m lattice should be tried first. Nobody has judged a picture: do not accept this ADR on the numbers alone.
