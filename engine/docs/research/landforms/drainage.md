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
