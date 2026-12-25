# ADR 0194: Sagebrush and rabbitbrush are grown as wood first, on the standing steppe's own addresses

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `shrubs` (`fan.rs`, `steppe.rs`), `materials` (`steppe::bushes`, a CPU twin of its placement, now public), `apps/stw` (wiring). Changes ADR 0126 points 1 and 4 for sagebrush and rabbitbrush.

## Context

Two faults meet in the same bush.

1. **Form.** The marched bush of ADR 0103 is four opaque ellipsoids. The grown bush of ADR 0126 has wood, but hangs its shoots round 14 to 18 balls, pointing every way. Photos (`/data/stw/refs/sage` bark0 to bark6) show limbs that fork close to the ground and fan out, separate leaning tufts with flat tops, leaves along upright shoots only, and a dark open foot. Width over height is 1.43 (Utah DWR range trend medians 0.86 m over 0.60 m).
2. **Place.** ADR 0126 puts its plants on the crown lattice of `shrubs`, ADR 0103 on two lattices of its own. At the hand-over one population fades out while another one fades in (hard rule 4; the flight check saw a ring).

## Decision

1. **Tips first, then wood.** `src/fan.rs` places the shoot tips of a plant in leaning tufts with flat tops plus a few low limbs. The skeleton is that set split in two across its widest spread, again and again, moving toward the middle of each part before the next fork. A branch fed by n tips is r0 n^p thick (p 0.50 to 0.56). Leaves stand only on the last shoots, which turn up.
2. **Age.** Sagebrush has five ages (0.32 to 1.08 m) with two individuals each, rabbitbrush five. A plant takes the individual nearest its own height, so an old one is not a scaled young one.
3. **Same bush at every distance.** (Built, off: see Results.) `stw_materials::steppe::bushes` repeats on the CPU, in integers, what `march` in `steppe.slang` decides: cell, existence, height, radius, place, colour number and hand-over number. `shrubs` grows a plant there up to 160 to 220 m, and the marched bush appears at the same address where the grown one stops.
4. **Light far away** follows the tuft a leaf belongs to, not one ball for the whole crown.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Better noise on the marched ellipsoids | No wood and no way into the crown. Its outline is already rough enough (note of cause-mossballs, 25 Dec) |
| More or smaller balls in ADR 0126 | Its shoots still point in every direction |
| Hand-over at 30 to 50 m | A 0.6 m bush is 50 px tall at 40 m in photo vv009 |

## Consequences

- `shrubs` depends on `materials` for the placement. A change to `march` or `densities` needs the same change in `bushes`.
- The far form knows no species: 6% of the bushes are rabbitbrush near by and sagebrush far away.
- With snow on the ground nothing is grown (as in ADR 0126) and the marched bush remains.

## Results so far (25 Dec, one night)

- Points 1, 2 and 4 (`STW_SAGE_B2=1`) won both blind pairs against ADR 0126 in the same places, rendered without `--materials`. With `--materials` on the crown lattice they have not been rendered yet.
- Point 3 (`STW_SAGE_B2_PLACE=1` on top) lost its blind pair very clearly: the standing steppe has fewer and smaller bushes near the eye than the crown lattice (30,190 plants against 67,494). To accept it, `densities` has to give the crown lattice's cover and sizes first. Until then the two populations of Context 2 remain.
- With the form on, `plants_are_dense_and_bounded` fails: the youngest sagebrush outgrows its crown (0.60 m of 0.32 with its stalks, radius 0.34 of 0.22).
- Not measured: the step in brightness at the hand-over, the cost on the reference GPU, a flight.

## How we would know we were wrong

A bush that moves, changes size or appears twice while one walks from 250 m to 100 m; a step of more than 5% in mean brightness across the hand-over; or a `shrubs_steppe` group above its slice on the reference GPU.
