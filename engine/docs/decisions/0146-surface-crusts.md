# ADR 0146: What grows and runs on old surfaces is one shared module

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** materials, geology; offered to terrain-micro, trees-conifer, trees-broadleaf, ground-litter

## Context

Old rock in the Wasatch is not clean. Counted in photos of Mount Olympus quartzite (`layers/materials/tools/crust_cover.py`), grey-black crust covers 18 to 29% of old faces and 7% of a floor that water still scours; grey-green lichen covers 5% of a steep slab and 27 to 30% of two of the three crest blocks. Moss is about 1% of the forest floor (US forest inventory plots, lane scout-understory) and shows in the photos only beside running water. The engine drew these as noise mottling inside single materials, each layer with its own colours, some of them wrong (`docs/research/measured-optics.md`).

## Decision

1. One Slang module, `layers/materials/shaders/include/crust.slang`, with a CPU twin, `src/crust.rs`: dark crust, grey-green foliose lichen, map lichen, orange lichen, moss, black water streaks.
2. **Causes set the shares** (`crust_site`): heat load from slope and aspect (McCune and Keon 2002, eq. 3), sky exposure, damp (see Consequences), altitude, rock type, and the age of the face. Varnish stays with geology's blocks, because it follows whole faces.
3. **Growth is a level set, not soft noise.** Sheets of crust, foliose lichen and moss are level sets of one rough volume field (0.5 m to 8 mm octaves), each guild with its own signs. The level is the quantile of the guild's share, and the part of the field a pixel hides widens the edge, so the cover of a wide pixel is the share itself. Round rosettes (map lichen, orange lichen, moss cushions) are warped spheres in two jittered lattices (0.125 and 0.03 m), cut by the surface; place, size, kind and the share at which one appears come from its integer hash, and it grows with the share, so nothing pops. A volume field cannot stretch on a wall. A sheet has a thin margin and a thick middle, and its tone runs from rust-black to grey: one flat tone read as camouflage. The first version used spheres for everything and read as polka dots; foliose lichen as rosettes read as stickers. Where rosettes cover under 0.4% (quartzite below the alpine zone) their two cell searches are skipped and the tint stands in.
4. **Streaks** are noise 8 times longer down the wall, or down the dip on slabs.
5. **The mean is divided out.** Satellites saw the crusts, so an owner divides by `crust_mean` of the wide face, not by the bare rock's mean.
6. Geology's rock face is the first user. A few blocks per hundred carry a fresh pale scar without varnish or crust.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More noise octaves with thresholds | What the rock had: soft mottling, no edges, no kinds |
| A growth simulation baked to pages | Needs the page bake of ADR 0018; the right step for map lichen mosaics close up |
| Each layer draws its own lichen | Colours and causes already disagreed between two layers |

## Consequences

The heat load formula was fitted for 30 to 60 degrees north. Damp is an argument that geology passes as 0 for now: its source, terrain's drainage window `terrain.drain_px` (ADR 0104), is not merged yet. Until then moss follows shade and joints only, and creek banks get no more than any other shaded rock. With it, damp comes from 19 m cells, so a splash zone will be as wide as a cell. Moss and the black streaks have no open spectrum; their colours are marked UNVERIFIED in the module.

## How we would know we were wrong

Cover counted on renders with the same tool leaves the photos' range, the mean over a face moves by more than 5% with distance (`tests/crust.rs` in materials; geology's own far and near test comes with terrain-b's next face), or critics prefer the rock without it.
