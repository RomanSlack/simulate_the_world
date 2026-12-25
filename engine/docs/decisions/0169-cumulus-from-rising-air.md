# ADR 0169: Cumulus as the sum of rising plumes, cut by a dry-air threshold

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `clouds` (the cumulus part of the density in `clouds_common.slang` and its CPU reference `thermals.rs`, the parameter block, one threshold table). Replaces decisions 1 and 2 of ADR 0098 (puff volume and dome) for liquid cumulus. Keeps its layer depth, light, full-resolution history, cirrus and ridge term.

## Context

A cumulus drawn as one outline from the coverage field, displaced by puffs, stays one closed object: each lump of the field becomes its own bell, thimble or egg. The first lane tried 23 variants. Its open faults were lone lumps, chips outside the outline and slabs where a cap cuts the dome.

Real fair-weather cumulus is many short-lived thermals over one condensation level. Neighbours share moist air, so a group has one flat base and several tops of different age.

## Decision

1. **Plumes.** Thermals sit at hashed places in planet-fixed integer cells of the moving air, in two sizes (cells of 1,900 m and 820 m, radii 330 to 750 m and 120 to 323 m, many small and few large). The cells are 3D and are read on the column sphere, so there are no cube-face seams. Eight cells per size are read.
2. **Life.** Each plume lives 18 to 43 minutes on the cloud clock (ADR 0042): it rises, matures, shrinks. Its phase comes from the hash. Lengths are chosen inside the range Dawe and Austin 2012 report for the larger clouds; the distribution is not fitted.
3. **Shape.** Strength is `r (1 - 0.36 q^2)^2`, where q is the distance over the plume's width. Width grows with height (entrainment), and height follows from the radius, a hash and the moisture of the group.
4. **Sum, then threshold.** Plumes add up. The 8 and 4 km coverage octaves give the moisture of a group, which adds a shared low layer and lowers the dry-air threshold. The threshold rises with height. A weak plume alone evaporates, the same plume in a group joins it.
5. **Edges.** Six octaves of noise (800 to 25 m), each displaced by the ones before it, move the threshold. Young plumes get round lobes between sharp creases and a 22 m skin. Old ones get the inverse pattern and a skin of up to 170 m.
6. **Base.** One smooth height field, tens of metres of relief.
   The eight shape numbers can be overridden with `STW_TH` while this is a trial. They become constants if the method is accepted.
7. **Cover.** The group area is `1 - (1 - cover)^2.4`, from the quantiles of the two octaves. The plumes fill it to the snapshot's cover.

View march, sun march, cloud shadows and sky light all read the same function.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More puff tuning | 23 trials; the fault is the single outline |
| Smooth minimum of plume shapes | Keeps each primitive readable, and a lone one never disappears |
| A simulated cloud volume | Not yet: needs a cache per region and a rule that keeps it consistent from orbit to ground |

## Consequences

- The plumes do not depend on the wind shear with height beyond the lean of ADR 0098.
- The calibration offsets were fitted to the four-octave field. The plume field uses them for its group threshold, which is an approximation.
- **State on 2026-12-25: off by default.** In blind reviews against ADR 0098 it lost at the owner pose and looking up, and won at low sun by a small margin. The faults are the outline of each plume showing as a dark oval on the base, and strong plumes standing alone as closed towers.
- Cover is right at 0.05 and 0.12 (0.048 and 0.133) and too high at 0.3 and 0.6 (0.388 and 0.769), which breaks the first limit below.
- Cost: about 1.3 times the puffs at the owner pose in one pair on a shared RTX 3090 (8.4 against 6.4 ms), an indication only. Flicker over 30 frames and the mean cover from orbit are not measured.
- The trials are in the layer's `experiments.jsonl`, t0 to t5.

## How we would know we were wrong

- Cover over a 40 km block differs from the snapshot's by more than a fifth.
- Clouds visibly pop or breathe at clock rate 1.
- The march costs more than 1.5 times ADR 0098 at the owner pose.
