# ADR 0175: Near grass as whole tussocks from a generated library

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** grass (draw and placement detail), its GPU buffers

## Context

Up to 54 m grass drew single quadratic blades, at most 64 per tuft from 6 m and 16 from 20 m, each
widened up to about ten times to keep the tuft's leaf area. At 8 to 25 m the field read as separate
straw sticks 2 to 4 px wide (critic-notes 7 and 15, NOTE-view-valley-to-grass). Every species had the
same blade with other numbers, and heads were cut out of a widened strip.

## Decision

- The unit is the tussock. `src/tussock.rs` grows 5 plants for each of 11 species in code at start-up.
  A tiller or stalk is an elastic strip clamped at the foot and bent by its own weight and by the
  crowding of its neighbours. Dead leaves lie round the foot. Spikelets, awns and hair branches are
  strips of their own, so a wheatgrass spike, a needle-and-thread awn and a nodding brome
  panicle have their own form.
- Placement stays on the same integer lattice, with the same species shares and patches. Dry patches turn the
  small species to sixweeks fescue (natives only, goals/valley-view.md), moist ones turn bluegrass to wheatgrass sod (integer rule).
- Five levels draw 448, 160, 96, 48 and 16 strips. A level is a random prefix of the plant, widened
  by the share left out. The level follows distance and the plant's own size and
  hands over continuously: leaving strips fade while staying ones widen.
- A strip never gets narrower than a pixel. Its opacity is true width over drawn width, so a 1 mm
  leaf at 10 m is a faint line.
- Strips are blended, so clumps are sorted far to near (scout-antialias, `order.rs`) and each level
  has eight strip orders, one per side the eye can be on.
- Wind moves the points by the shared field (ADR 0100), a stalk and its head together.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More single blades per tuft | Same blade everywhere, and heads and thatch stay cut-outs |
| Strands cut in the fragment shader of a wide strip (view-valley) | Good and cheap past 10 m; flat fans up close |
| Tussock pictures baked to an atlas | Best filtering per triangle past 20 m; needs a relight model and view blending, a candidate for grass-b3's range |

## Consequences

Nine draw buckets instead of four (capacity per bucket halved, total memory about equal), about 2 MB of
library. New species need a row in `HABITS`. Snow burial and walker contact are simpler than for the old
blades and need their own check.

## How we would know we were wrong

A blind review prefers the blades at the walk or owner pose, a visible line at 22 to 54 m, or
`grass.draw` above 1.5 times its old cost on the reference machine without a clear gain.

## State on 2026-12-25

Off by default (`STW_TUSSOCK=1`). By the test above it was wrong in this form: blind reviews preferred the blades at 1 to 6 m
and at 2 to 50 m. Known: leaves and feet were judged better than the blades', heads and everything from 6 to 30 m worse.
Not known: whether drawing levels by distance alone cures the smear, exclusive cost, snow, walker contact.
Recommended: take leaf shape and thatch into the blade path first, keep its heads, and reopen the library only if that is not enough.
