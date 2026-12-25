# ADR 0090: One planet-fixed tree map for mountain conifers

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-conifer (stand, near placement), apps/stw (resolve, engine wiring); reads geology's rock field

## Context

From 100 m to 3 km the mountain conifers read as evenly spread round dots of one size, where the
vv014 photo shows narrow dark trees packed into bands along draws and ledges with bare rock between.
Two things caused it:

- The stand pass decided crowns per pixel, from a 3D lattice tested against the pixel's own tangent
  plane. On rough rock neighbouring pixels disagreed about which crowns exist, so a crown was a dot
  and could not be a tall thin object.
- Near instances and the stand placed trees by different rules, and the near placement ignored the
  rock field.

## Decision

1. **The CPU decides every tree once.** `NearPlacement::trees` walks ecology's level-21 cells (3.5 to
   5.5 m, at most one tree each). Existence, size, species, form and position are a function of the
   cell, the seeds and the data. Ground terms use planet-fixed tiles and integer millimetre sums so
   that they do not depend on the window asked for.
2. **Where trees stand** follows the ground: hollows at 8, 30 and 100 m, ledges (ground flatter than
   the face around it), soil pockets of the rock mask and shaded aspects raise the suitability; steep
   slabs lower it. The measured cover (lidar on class 1 rock, June albedo elsewhere) sets the
   threshold. Bushy young trees seed the fringes of a band and single small ones root in cracks.
3. **One map, two renderers.** Near instances (ADR 0026) and the stand shader read the same trees. The
   map is a 2560 x 2560 window (about 11 km) of two words per cell, with a 4 x 4 cell skip level.
4. **Far trees are traced.** The stand pass walks the view ray through the map and meets each tree as a
   tiered cone at its own base height; the sun ray from the hit, or from the ground, does the same for
   shadows. The resolve composites a tree as opaque over rock and ground.
5. **The handover moves in** from 1000 to 800 m to 420 to 300 m: the traced spire keeps a crisp crown
   where the instances' far cards blur into round tops.
6. The map is built in place only on the very first frame. Later it is rebuilt on a thread when the
   camera is 700 m from its middle and uploaded over 50 frames into a second buffer. Live flight takes
   it when it is ready; headless runs take it after a fixed 200 frames (480 until 2026-12-25: too late for the Dive), so replays repeat.
7. A crown loses sky light to the taller trees within 7 m of it, read from the same map, so a band is
   dark inside and lit at its tips.

Pinyon and juniper keep the stand's round crowns, as do broadleaf communities.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Spire profile inside the per-pixel lattice test (`wip/trees-conifer/0034-spire-crowns`) | Taller crowns, but each pixel still guesses its own trees. The spire profile idea is kept |
| Occupancy noise per cell (`trees-conifer/0033-clumping`) | Clumps, but blind to draws and ledges. Clumping on rock is kept as the noise term |
| Instancing every tree out to 3 km | About a million trees in the window |

## Consequences

- A tree has one position, height, width and species at every distance.
- 106 MB of GPU memory for the two map buffers, and about 0.7 s of CPU at the first frame (pod).
- Trees beyond the window (5.5 km) and trees narrower than a pixel fall back to the old statistics.
- Trees do not break the skyline: sky pixels draw none.
- The app's forest floor (`duff.rs`) still follows the instances' applied cells.

## How we would know we were wrong

Two overlapping windows disagree about a tree; the stand pass costs more than 1.5 times the old one in
an uncontended run; or a blind comparison with the vv014 photo prefers the old trees.
