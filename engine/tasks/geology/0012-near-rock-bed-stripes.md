---
id: geology-0012
layer: geology
title: Evenly spaced black bed stripes on near rock (quartzite bed steps at B3/B4)
status: claimed
owner: Codex
branch: geology/0012-olympus-rock
claimed_at: 2026-12-12
depends: [geology-0001]
metric: visual at B3/B4 (gallery 1400, 1402); flat-share and shimmer unchanged; owner view and vv014 unchanged
---

## Goal

Near rock (under about 500 m) shows regular, evenly spaced black stripes across a whole exposure. Example: 60 m above the Big Cottonwood Creek canyon mouth (water-rivers gallery 1400; `--stand 40.622750,-111.754933,45,-40 --eye 60 --utc 2012-06-25T21:00`). Real quartzite shows broken, irregular ledges instead.

## Diagnosis (terrain5, 2026-12-12, L40S, gallery 1402)

**The cause is the 1.5 m bed term** in `layers/materials/shaders/include/quartzite.slang` (`qz_stairs` with `u = s / QZ_BED`, plus the partings):
- `STW_QZ_OFF=8` (beds off) removes the stripes.
- Joints off (48), blocks off (128) and packages off (4) do not remove them.

**Why it looks wrong:**
1. Every bed has a riser along its whole length. The warp is weak (0.35 x 1.5 m on 8 m cells), so the traces are parallel lines at a constant spacing across 100 m.
2. The riser is a near-vertical facet facing down the slope's horizontal direction. When it faces away from the sun it gets only the sky term, so it renders nearly black. `stair_comp` then brightens the treads to keep the mean, which doubles the contrast.
3. The tread is the guessed bed plane (30 deg dip, unmeasured). The package term is already faded beyond 2.5 km for that reason; the bed term is not.

**Visibility at the scored views** (beds on vs off):
- Owner view: 0 pixels change by more than 4 DN.
- vv014: 0.09% of pixels change by more than 16 DN, all on one near outcrop. They read as plausible ledge specks, not stripes.

So this is a close-range (B3/B4) defect.

## Plan (candidates)

- Make risers intermittent: present along 30 to 60% of each bed, by joint-block hash, with varying height.
- Stronger and multi-scale bed thickness warp.
- Give risers a sky and bounce floor so a shadowed ledge is dark grey, not black.
- Optionally fade the bed steps where the terrain slope is under the bed dip.

## Acceptance

- No regular stripe pattern at the gallery 1400 pose. Measure: autocorrelation of luminance across the beds, with no peak above 0.3 at the bed period.
- Rule 4: rock mean albedo within 2%.
- ADR 0010 shimmer check on a slow pan.
- Owner view and vv014 within run noise.

## Lead decision (2026-12-12)

- Dark risers are physically plausible. The perfect regularity is the defect.
- Vary the bed spacing from a sourced quartzite bed-thickness distribution, and break the risers along strike.
- Stop the light compensation brightening the treads.
- Low priority (close range only). terrain5 takes it after geology-0010.

geology-0013 is to be done with forest1 after geology-0010; proposal sent.
