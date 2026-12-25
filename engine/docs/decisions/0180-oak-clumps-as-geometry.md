# ADR 0180: Oak and maple brush near the camera as grown multi-stem clumps

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** shrubs (near and middle distance); reads the trees' sun depth map contract

## Context

Between about 110 and 400 m the Gambel oak thickets are spheroids found by a ray walk in `shrubs.surface`, and within 110 to 160 m they are leaves scattered on lobes (ADR 0095). Neither has an inside: from the low flight the slope reads as a smooth green mound or a print on the ground. The photographs (`refs/olympus/ascent-05`, `ascent-13`) show separate tufted masses, dark between and below, with an uneven top.

## Decision

- **Plants.** Eight forms are grown once at start from integer hashes (`src/oak_grow.rs`): 5 to 9 ramets from one root patch, crooked, leaning out, 3 to 12 cm across at the foot; boughs to 62 tufts on the skin of the canopy; 512 shoots; eight leaves at each shoot tip. Three forms for tall thicket (bare below), two for middle height, one low, two for a clone's rim (leafy to the ground).
- **Placement.** Unchanged: the crowns of `NearPlacement::place`, so the lattice, hashes, cover, patches, clone heights and tints are those of `shrubs.surface`. In the foothill zone a crown on a conifer grove's ground (`shrub_owns` under 0.5) is not drawn.
- **Drawing.** One compute pass culls up to 262,144 placed clumps and picks a level; one indirect draw per level pulls records by vertex index. Leaves as bent cards, shoot rosettes as cut cards, tufts as low domes that together close the shell. Within a level the first k records are drawn, grown to keep the leaf area.
- **Light.** Each record carries its optical depth by direction and its sky share, marched through its own form's leaf area once at start. Leaves use `materials/foliage.slang` resolved, cards and domes its random cluster. Clumps cast into the trees' sun depth map.
- **Handover.** Each crown passes to `shrubs.surface` at its own hash between 250 and 400 m.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Better spheroids in the ray walk (`shrubs`) | No stems, no gaps and no outline against the sky; stays the far model |
| Clone height field (`shrubs-b2`, ADR 0167) | A second method for the same fault; could replace the far model here |
| Clone-sized meshes | Fewer instances, but the lattice crowns of the far pass would not be the same plants |

## Consequences

The far pass skips its view walk inside 250 m. New memory: 1.2 MB of forms, 17 MB of lists, 17 MB of placements. The placed disc has a radius of 472 m, and placing it takes much longer than the 160 m one did.

## How we would know we were wrong

It is off by default (`STW_OAK=1`): its first version won a blind review at 25 m above the brush and lost one at 120 m.

A ring at 250 to 400 m in a flight over oak; a blind review that prefers the leaf crowns; `shrubs_near` above its share of the frame on the reference machine.

## Known and not known (2026-12-25)

- Known, for the state at cfe5b2f1d (RTX PRO 4500, shared card, indicative): `shrubs_near` p50 2.19 ms at 120 m (0.14 without the clumps) and 5.07 ms at 25 m (8.46 without). Blind reviews were of the first version only: won at 25 m, lost at 120 m.
- Not known: whether the handover shows, snow, flight, noon light, triangle counts, time on the reference machine. The last shading step (one body per clump) and the off switch as default were written after the last build and have never been compiled. No crate tests or clippy ran.
- A narrower decision may be the right one: clumps only to about 60 m, where they won, and the ray walk beyond.
