# Glacial troughs (form-troughs, stream 28): no generator of their own

**Result.** Between 1 m and 25 m the walls of Little Cottonwood canyon show no relief that has to be blamed on the ice.
Slabs, ribs, gullies and the foot of the slope describe what the lidar holds. So there is no `troughs.rs`; what
was learned goes to the lanes that own those forms. The trough itself (U section, truncated spurs, hanging
valleys) is hundreds of metres wide and already in the 32 m survey.

Measured on 1 m lidar (USGS 3DEP 2020), E 434500 to 443000, 64 m windows, after taking out the same smooth
surface of 32 m block means. Repeat with `troughs_measure.py`. 90% ranges come from redrawing 500 m reaches.

## Was there ice at this height?
Nobody we found gives a trimline here (Laabs et al. 2011 date the moraines at the mouth and give no thickness for this reach).
Derived: the floor falls 0.084 (1678 m at E 435000, 2098 m at E 440000). With 100 kPa at the bed that is 135 m of
ice, or 225 m with a shape factor of 0.6. So 30 to 150 m over the floor counts as "under ice", 350 to 700 m as "above ice".
Both 100 kPa and 0.6 are estimates.

## Under ice against above ice, same slope and side
| ground | windows under/above | relief at 1, 4, 16 m, under / above | along/up |
|---|---|---|---|
| 38 to 44 degrees | 91 / 741 | x0.83 (0.76 to 0.95), x0.81, x0.75 (0.67 to 0.86) | x0.91 (0.82 to 1.01) |
| 44 to 60 degrees, nearly all rock | 43 / 474 | x1.04 (0.91 to 1.11), x0.99, x0.88 (0.74 to 0.97) | x0.71 (0.67 to 0.85) |

`along/up` is the slope of the relief along the valley over the slope up the wall: ribs and gullies raise it, steps and
grooves that run with the ice lower it.
- **The rock itself is as rough under the ice level as above it** (44 degrees and more). Below that, the walls are smoother because
  more of them is covered: smooth windows (octave 1 under 0.2 m) are 88% under against 71% above at 30 to 38 degrees,
  51% against 35% at 38 to 44, 4% against 4% from 44 to 50.
- **The turn of the relief is real but not proof of ice.** `along/up` is 0.86 to 0.91 below 150 m and 1.15 to 1.27 from 350 m up, on both
  sides. In the hillshades of 12 of the 43 low windows most hold the edge between outcrop and apron, which runs level; none
  shows a groove or a flute. Slopes that never held ice may do the same at their foot: not tested.
- **No plucked side.** Steps that drop down-valley would give a negative skew of the slope along the ice. The south wall
  has +0.3 to +0.5 and the north wall +0.5 to +1.0 at 200 to 900 m, above and below the ice alike: that is the joints.
- **Test squares.** The rule (E km + N km) % 3 splits this one canyon badly. Relief under/above for 38 to 60 degrees
  is x0.80 (0.67 to 0.93) in fit and x1.03 (0.69 to 1.39) in test: the test squares alone do not confirm that lower walls are smoother.
- **What we could have missed.** Synthetic ridges along the ice, added to real windows, move `along/up` from 1.05 to 1.00 at 0.2 of
  the wall's own relief and to 0.90 at 0.4. Ice-made relief under about a third of the total would stay unseen.
- **Not visible at 1 m at all:** polish and striae. They belong to the bands under 1 m.

## Floor
Ground under 18 degrees near the creek is till, fans and rockfall, not scoured rock: octaves 0.10, 0.17, 0.27, 0.34, 0.46 m at 1 to
16 m (30 windows, median). One group of rock knobs stands out of it near E 442050 N 4491650, the largest about 75 x 35 m,
long side roughly along the valley (read off the hillshade).

## The two generators that already run (their files of 00:41, 10 windows each, so rough numbers)
| place | lidar octaves 1, 2, 4, 8, 16 m | slabs | cirques |
|---|---|---|---|
| wall under ice | 0.35 0.63 0.95 1.20 1.65 | 0.27 0.43 0.59 0.66 0.72 | weight 0 |
| wall above ice | 0.40 0.72 1.18 1.95 3.03 | 0.29 0.40 0.56 0.55 0.79 | not checked |
| floor | 0.11 0.18 0.28 0.34 0.60 | weight 0 | weight 0 |
| hanging valleys, 2440 to 2750 m | 0.08 0.14 0.25 0.34 0.47 | weight 0 | 0.33 0.51 0.76 1.04 0.96 at rock = 1, weight 0.36 |

Slabs give 3/4 of the relief at 1 m and a quarter to a half of it at 16 m: the rest has to come from ribs and gullies on top.

## Tried
- 00:39 ice-parallel relief by height over the floor, all slopes: none, along/up is over 1 on most walls.
- 00:43 cover instead of scour as the reason for smoother low walls: holds under 44 degrees, not needed above.
- 00:47 along/up turn on steep rock as a trough factor for ribs: dropped after looking, it is mostly the outcrop's lower edge.

## Limits
One canyon, granite and quartzite not separated. A trough with a bare floor (Uinta, Sierra) may differ: there `cirques::raw_along` with the
valley's direction is the generator to use.
Source: Laabs, Marchetti, Munroe et al. 2011, Quaternary Research 76, 272 to 284 (searched for thickness, trimline, polish; it reports polish on quartzite moraine boulders only).
