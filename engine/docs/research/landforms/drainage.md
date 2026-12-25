# Does water run downhill? The property, the lidar and the landforms

2026-12-25, bind-drainage. Tool: `layers/terrain/tools/drainage.py` (its head explains every number).
Everything here was measured unless marked otherwise.

## The property

Real ground has pits, so "no pits" is the wrong test. A coarse surface (32 m means, cubic spline) is refined, by
the lidar or by landforms, and we count only what refinement **adds** to the coarse surface's own faults:

- **pit_share:** cells more than 0.1 m under their lowest way out.
- **dam01:** places along coarse channels (1 ha or more upstream) where water must rise more than 0.1 m to go on.
  1 minus the total is the share of channels that keep falling.
- **lost:** places whose water, 64 m further down, is more than 16 m from any coarse channel.

A surface passes if the mean over four windows of its slope class stays under what the mean of four random
lidar **fit** windows stays under 95 times in 100, at 4 m and at 1 m. Floors: 0.002, 0.01, 0.02.
237 windows of 512 m: 134 fit, 103 test (split by 1 km square, as `landform_stats.py`). Water levelled by the survey is left out.
Slope stands in for ground type here: the windows carry no geology.

## The lidar (1 m, mean over windows)

| Slope, degrees | Windows fit / test | Channels that keep falling, fit / test | Pits per hectare | Cells in pits | Pit volume, mm over the window | Lost |
|---|---|---|---|---|---|---|
| 0-3 | 26 / 25 | 84.2% / 83.0% | 3.1 / 3.2 | 2.2% / 2.4% | 8 / 11 | 30% / 30% |
| 3-10 | 22 / 19 | 94.1% / 84.8% | 1.8 / 2.5 | 1.1% / 2.3% | 7 / 34 | 33% / 38% |
| 10-20 | 22 / 10 | 93.9% / 93.2% | 1.3 / 3.0 | 0.7% / 0.7% | 12 / 4 | 31% / 24% |
| 20-30 | 26 / 20 | 97.6% / 99.5% | 0.5 / 0.3 | 0.1% / 0.0% | 1.0 / 0.2 | 17% / 13% |
| 30-40 | 31 / 24 | 99.9% / 99.6% | 0.03 / 0.1 | 0.0% / 0.0% | 0.1 / 0.0 | 10% / 16% |
| over 40 | 7 / 5 | 99.4% / 98.0% | 0.4 / 0.2 | 0.0% / 0.0% | 0.1 / 0.0 | 3% / 6% |

Over 20 degrees water practically never climbs. Under 10 degrees one channel place in six to seventeen has a dam.
The coarse surface alone already dams 5 to 10% of channel places under 10 degrees.

**Does held-out lidar pass?** Share of random groups of four test windows under each limit at 1 m:

| Slope | pit_share | dam01 | lost |
|---|---|---|---|
| 0-3 | 94% | 75% | 95% |
| 3-10 | 99% | 70% | 80% |
| 10-20 | 58% | 78% | 99% |
| 20-30 | 100% | 100% | 98% |
| 30-40 | 100% | 87% | 78% |
| over 40 | 100% | 41% | 56% |

95% was the aim. So the limits are firm at 20 to 30 degrees and only a warning elsewhere: under 20 degrees roads, dams and
yards of the built valley differ from window to window (not separated here), over 40 degrees there are 7 and 5 windows.
I did not widen a limit after seeing this.

## The blend of landforms

`sum(w raw) / max(1, sum w)`, cell means taken out once with form-sum's quadratic B-spline, laid on the 32 m means of
test windows, read at 2 m. This is a copy of form-sum's rule in the tool, **not its height pages**, and the Site fields come from
the window (ground chosen by slope), not from form-place. The real pages follow below. Limits come from the same lidar windows read at 2 and 4 m.

12 forms as pushed at 00:48, four windows per class:

| Slope | Channels that keep falling, blend / lidar | Pits per hectare, blend / lidar | Deepest pit, m, blend / lidar | Verdict |
|---|---|---|---|---|
| 0-3 | 98.0% / 94.6% | 0.31 / 1.09 | 0.4 / 1.9 | passes |
| 3-10 | 78.7% / 78.5% (coarse alone 81.3%) | 0.33 / 1.73 | 9.6 / 9.7 | passes |
| 10-20 | 94.9% / 94.4% | 0.41 / 0.99 | 0.8 / 3.1 | passes |
| 20-30 | 100% / 99.7% | 0.16 / 0.02 | 1.2 / 0.8 | passes |
| 30-40 | 98.3% / 100% | 0.85 / 0.00 | 4.7 / 0.0 | over: dams 1.6%, limit 1.0% |
| over 40 | 97.5% / 98.9% | 1.51 / 0.07 | 6.3 / 1.1 | over: dams 2.7%, limit 1.0% |

The mean of all classes looks fine (94.2% against 93.9%). It hides the steep ground behind the roads and dams of the valley.

**The cell mean is not the cause.** Channels that keep falling: hump of `zero_mean` 94.4%, B-spline 94.2%, mean left in 94.2%,
a rule that only scales banks 94.4%. The hump does dig deeper pits over 30 degrees (9.3 and 11.9 m against 4.7 and 6.3 m for the B-spline).

**What helps: `landforms/falling.rs`.** Where 3,000 to 10,000 m2 drain through a place, heights are bent softly under
2 x slope + 0.05 m. The factor 2 m is l / 2 pi for waves of 12 m, set before the run and not tuned. 11 forms (port-soil, fc950f511), 11 test windows:

| Slope | Windows | Channel places dammed by relief, without / with | Limit | Pits per hectare, without / with / lidar | Height RMS, m |
|---|---|---|---|---|---|
| 30-40 | 6 | 1.5% / 0.1% | 1.0% | 0.83 / 0.46 / 0.09 | 1.19 / 1.03 |
| over 40 | 5 | 1.7% / 0.0% | 1.0% | 1.21 / 0.72 / 0.05 | 1.61 / 1.45 |

It passes there. It is no proof: it bounds how high a dam gets. Pits away from channels stay 5 to 14 times too many.

**Which form.** Blend without it: gullies dams most at 30 to 40 degrees (1.5% to 0.4%), ledges makes most pits over 40
(1.21 to 0.81 per hectare). Leaving gullies out is no cure: the others gain weight and pits triple (0.83 to 2.56).

## form-sum's real pages (01:26)

Level-23 pages of the baked region (upper American Fork, 4 x 4 level-19 pages; the inner 1,443 ha), read at 2 m. pages-none = today, pages-ALL2 = six forms with keep_falling,
pages-ALL = the bake of 01:11, which I take to be the same forms before the rule. Split by the slope of the level-18 cell a place lies in. Dammed: water must rise over 0.1 m.

| slope | channel places | coarse surface | today | six forms, before the rule | six forms with it | same, without cells cirques move over 3 m |
|---|---|---|---|---|---|---|
| under 30: dammed | 3,652 | 3.8% | 5.4% | 11.0% | 6.2% | 6.0% (today 5.3%) |
| 30 to 40: dammed | 272 | 0.0% | 0.0% | 0.0% | 0.0% | 0.0% |
| over 40: dammed | 3 | 0 of 3 | 0 of 3 | 0 of 3 | 0 of 3 | 1 place left |
| under 30: pits per ha (deepest) | 931 ha | 0.03 (5.7 m) | 0.06 (6.1 m) | 1.30 (6.5 m) | 0.54 (6.3 m) | 0.46 (6.3 m) |
| 30 to 40: pits per ha (deepest) | 380 ha | 0.00 | 0.00 | 0.01 (1.1 m) | 0.01 (1.1 m) | 0.00 |
| over 40: pits per ha (deepest) | 132 ha | 0.00 | 0.00 | 0.14 (1.1 m) | 0.11 (1.1 m) | 0.00 |

Reading: over 30 degrees no channel place is dammed, limit 1.0%. Under 30 the forms add 0.8 points to today's pages. The rule cut what the forms add from 5.6 to 0.8 points.
By window instead of by place (12 windows of 540 m with a median slope of 30 to 40): 3.6% dammed, coarse surface alone 2.8%, today 3.3%. The relief adds 0.8 points, limit 1.0: passes, narrowly.
Weak: one region without lidar; only 3 channel places over 40 degrees, so that row proves nothing for channels; the limits were set per window, not per place.
Cirques move 87% of the cells by more than 0.05 m and 14% by more than 3 m (most 24.2 m). The table leaves out the 14%; leaving out 87% leaves no steep channel place to count.
Pits per hectare of real ground (lidar test windows, elsewhere, read at 1 m): 0.3 at 20 to 30, 0.1 at 30 to 40, 0.2 over 40 degrees. Not covered: levels 19 to 22, ledges and gullies (not in ALL).

## Tried

- 2026-12-25 zero_mean as the cause of dams: not confirmed (above).
- 2026-12-25 taking the mean out by scaling banks only (`banks`): dams no less, leaves up to 2.6 m of cell mean over 40 degrees. Dropped.
- 2026-12-25 one limit per window and number: nearly every lidar window broke one of 30 limits. Replaced by groups of four windows.
