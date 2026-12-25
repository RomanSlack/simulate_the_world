# ADR 0179: Broadleaf crowns grown from the light inwards

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-broadleaf (cottonwoods, box elder, peachleaf willow)

## Context

The crowns of ADR 0094 colonise one cloud of points at one step length (0.42 m for a 20 m tree).
Limbs therefore run bare from the fork to the foliage: tube, then wire, then leaf cloud
(critic notes, point 12 of 2026-12-24). The middle branches do not exist.

## Decision

1. **Light first.** Hashed points fill the outer shell of the crown, denser outside and above. Each
   point is one leafy branchlet (1,700 to 6,400 a tree). Crown height and width come from the same
   species table and height as before, so a place keeps its tree size.
2. **Nested clusters.** The points are split five times, from 4 to 7 limbs down to single branchlets.
   A cluster gets one branch, grown from the branch of the cluster around it to its farthest point.
   This is space colonisation (Runions, Lane and Prusinkiewicz 2007, "Modeling Trees with a Space
   Colonization Algorithm") with a kill distance that shrinks by about half per order. Clusters draw
   together, which leaves gaps between the sprays.
3. **Pipe rule from the shoots down** (Shinozaki et al. 1964): r^n sums over the children. The
   exponent n is solved so that the trunk has its measured diameter.
4. **Weight.** Each piece of wood turns down by the load beyond it, less where it is thick. The
   constant is judged by eye.
5. **Shade and age.** Inner limbs keep 10 to 21 dead, broken branches, some across the live ones. One
   bough in twenty is dead, the others carry 0.25 to 1.75 times the mean leaves. About two trees in
   three divide low into several big stems, except narrowleaf cottonwood.
6. **Leaves by their stalks.** Alternate leaves (2/5 turn) on cottonwood and willow, opposite pairs of
   pinnate leaves with five leaflets on box elder. Counts per shoot follow the light at the shoot.

Seven shapes per species. Aspen, maple, birch, chokecherry, oak and the shrub willows keep the crowns
of ADR 0094. Leaf records, leaf light and far thinning stay as they are there.

## Alternatives considered

| Option | Why not |
|---|---|
| More points and a shorter step in ADR 0094 | One scale still gives no order between limb and twig |
| Particles that flow from the leaves to the trunk (Rodkaew et al. 2003) | Fork angles come out narrow; fork heights are hard to steer |
| Hand-set recursion (Weber and Penn 1995) | Branches do not know where the light is, so the outline needs a mask |

## Consequences

- More thin wood per tree, drawn only above 350 pixels of tree height.
- The mesh library grows from 1.68 to 3.90 million triangles (62.9 to 152.4 MB). `STW_LIGHT_TREES=0` restores
  the old crowns.
- Crowns fill their nominal radius, so they look wider than before (31% and 21% on two trees measured in
  pictures). Not yet checked against the canopy cover of ecology.
- Blind review: better near and in groves, slightly worse in the owner view, where small far trees look
  like lollipops.
- Not yet known: cost on the reference machine.
- Constants for bending, spray flatness and shade are judged from photographs, not measured.
- The library is floating point on the CPU, like the crowns before it: equal on one machine, not
  proven equal across machines.

## How we would know we were wrong

A blind comparison against the ADR 0094 crowns at 12 m and at 300 m picks the old ones, or the
draw pass costs more than 1.5 times as much near a grove.
