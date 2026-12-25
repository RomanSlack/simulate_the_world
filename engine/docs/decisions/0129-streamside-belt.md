# ADR 0129: The plant belt of canyon creeks follows the water

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-broadleaf, water-rivers (one CPU query), ecology (placement along creeks), apps/stw

## Context

A Wasatch canyon creek is walled in by plants: dogwood and willow lean over the water, alder
and birch stand on the wet bank, cottonwoods close the canopy from the first terrace. The
whole belt is 10 to 30 m wide. The ecology field maps riparian communities on 30 m cells, so
its strip is wider than the belt, often beside the creek, and holds every species at random.

## Decision

1. Along creeks above 1,450 m the belt is placed from the channel itself
   (`trees-broadleaf/src/streamside.rs`): each candidate knows its distance to the water's edge
   and its height above the water beside it (`Rivers::near_channel_plane`), and each species
   has a band in both, plus an upper elevation. Ground more than 28 m away or 4 m above the
   water keeps its ecology community. Existence and species come from integer hashes against
   24 bit thresholds, as in `place.rs`.
2. Scoured bars (discs of 4 to 10 m, near the water) stay almost bare. Each species has its own
   patches, so neighbours tend to be of one kind.
3. New species: redosier dogwood, thinleaf alder. Herbs (lady fern, thimbleberry, cow parsnip)
   are made of the same leaf records without a wood mesh, and are drawn to 115 m.
4. No conifer placed by the near stand roots closer than 1 m to the water.

## Alternatives considered

| Option | Why not |
|---|---|
| Finer riparian cells in the ecology pages | A new data build, and still no distance to the water |
| More weight on riparian groves (`GROVE_*`) | Groves are for the open valley floor. They cannot order species from the water outward |
| Herbs in the grass layer | Its blades cannot make a frond or a palmate leaf |

## Consequences

- Cover values are judged from photographs and the community type descriptions, not fitted.
- `trees-broadleaf` now depends on `water-rivers` (CPU side only).
- The belt ends at 3 km with the other near trees. Farther away the stand draws the 30 m strip.

## How we will know it worked

Blind photo reviews at the poses of `bench/canyon_set.sh`; `tests/streamside.rs` checks the
order of the species from the water outward.
