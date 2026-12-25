# Crown shape by species: measured numbers for the tree and shrub layers

Written 2026-12-24 (scout-crowns). Every number is reproducible with `layers/trees-conifer/tools/fia_crowns.py` unless a source is named. "Judged" and "UNVERIFIED" mark what no measurement covers.

## Method and its limits

- **Trees**: FIA Utah tree table (FIADB), live trees with a measured height, twelve Wasatch counties (all of Utah for both cottonwoods and box elder, which are rare). DBH, height and crown ratio are field data. FIA plots lie in forest, so lone valley trees are under-sampled: they are wider and lower-branched.
- **Crown ratio** is uncompacted: live crown length over height. Crown base over height is 1 minus it.
- **Crown width** is not measured by FIA. It is the Forest Vegetation Simulator's Utah equation (`vie/cwcalc.f`; Crookston 2005 for the conifers except limber pine and for aspen, Bechtold 2004 for the rest) at each tree's own size, crown ratio, elevation and basal area. Its spread is therefore smaller than nature's.
- **Outline** is terrestrial lidar: Ferrarese, Affleck and Seielstad 2015, Silva Fennica 49(1) 1106, table 2.

## Size and proportions (10 / 50 / 90%)

| species | n | DBH / height | crown ratio % | crown radius (m), h in m | 10 / 90% around it |
|---|---|---|---|---|---|
| Douglas fir | 2,682 | .0124 / .0177 / .0271 | 50 / 80 / 95 | 0.432 h^0.59 | x0.77 / x1.31 |
| white fir | 1,310 | .0137 / .0198 / .0302 | 66 / 90 / 98 | 0.391 h^0.58 | x0.80 / x1.26 |
| subalpine fir | 4,064 | .0115 / .0155 / .0218 | 65 / 85 / 99 | 0.302 h^0.55 | x0.82 / x1.21 |
| Engelmann spruce | 2,033 | .0131 / .0179 / .0263 | 70 / 90 / 99 | 0.565 h^0.49 | x0.81 / x1.25 |
| limber pine | 214 | .0155 / .0249 / .0441 | 50 / 85 / 95 | 0.187 h^1.03 | x0.70 / x1.41 |
| aspen | 8,746 | .0098 / .0144 / .0205 | 20 / 35 / 60 | 0.349 h^0.69 | x0.77 / x1.32 |
| narrowleaf cottonwood | 146 | .0145 / .0218 / .0312 | 40 / 65 / 90 | 0.135 h^1.24 | x0.72 / x1.43 |
| Fremont cottonwood | 153 | .0113 / .0167 / .0366 | 45 / 70 / 93 | 0.149 h^1.10 (narrowleaf's equation) | x0.63 / x1.86 |
| bigtooth maple, per stem | 3,681 | .0115 / .0170 / .0278 | 40 / 70 / 95 | 0.254 h^1.00 | x0.66 / x1.53 |
| Gambel oak, per stem | 6,947 | .0146 / .0229 / .0333 | 35 / 60 / 75 | 0.132 h^1.21 | x0.68 / x1.47 |
| box elder | 29 | .0112 / .0185 / .0242 | 50 / 68 / 80 | 0.250 h^0.96 | x0.75 / x1.43 |
| willows | 0 | none found | none found | none found | UNVERIFIED |

Median crown width over height by height:

| | 2 to 5 m | 5 to 8 | 8 to 12 | 12 to 16 | 16 to 20 | 20 to 25 | 25 to 35 |
|---|---|---|---|---|---|---|---|
| subalpine fir | .35 | .28 | .22 | .18 | .16 | .15 | .14 |
| Engelmann spruce | .58 | .44 | .34 | .29 | .26 | .23 | .21 |
| Douglas fir | .49 | .41 | .34 | .29 | .27 | .24 | .21 |
| white fir | .42 | .36 | .31 | .26 | .24 | .20 | .18 |
| aspen | .40 | .42 | .36 | .30 | .27 | .26 | .23 |

Two things follow. A constant width over height is wrong for conifers and aspen: small trees are broad, tall ones narrow. And spruce is about 1.6 times as wide as subalpine fir at the same height, which is the strongest cue between the two from a distance.

## Outline

Radius over the largest radius at height z in the crown (0 base, 1 top) follows z^a (1 - z)^b over its maximum:

| species | a | b | widest at | at half height |
|---|---|---|---|---|
| Douglas fir | 0.2405 | 0.558 | 0.30 | 0.94 |
| subalpine fir, lidar | 0.125 | 0.697 | 0.15 | 0.80 |
| subalpine fir, lidar and 6 photographed crowns (used) | 0.137 | 0.745 | 0.16 | 0.79 |
| Engelmann spruce, white fir | subalpine fir's | | | proxy, judged |

A cone has 0.50 at half height. At the very tip the curve is too blunt (0.8 m radius one metre under a Douglas fir's top; the paper's own error is about 0.26 m), so the engine lets a crown widen by at most 0.4 m per metre below the tip (judged; the photographed firs show 0.3 to 0.5). That also makes saplings cones. Own check (rough): 1,681 crowns segmented as isolated in the 2 Lake Blanche lidar tiles (spruce and fir, 19 to 22 points per m2), radius as the 90th percentile of the returns by height. At half the tree height the median crown keeps 0.70 to 0.72 of its largest radius, at three quarters 0.42 to 0.50. That is a bullet, not a cone. The same check gives radius over height falling from 0.34 at 3.5 to 6 m to 0.24 at 18 to 30 m: the trend agrees, but these radii are 1.5 to 2.4 times the table's. They are lone trees, and clumps of two or three stems and the shrubs under them count as one crown, so they are an upper bound. Only the engine's open-grown variant (1.4 times the stand median) leans on them, and on the 0.23 to 0.47 of six photographed lone firs.

## Boughs

- Douglas fir carries at least 15 branches per annual segment, whorl and interwhorl together; angle from the vertical grows from the tip to the crown base (Weiskittel et al. 2007).
- Old coastal Douglas fir: up to 57 to 64 branches per metre in the upper crown, falling to under 1 per metre at the base; length = 0.741 d + 0.47 m at 20 years (d in cm) (Ishii and McDowell 2002).
- Subalpine fir: "Primary branches stiff, whorled at right angles to axis" (Flora of North America). A growth simulation gave 75 to 78 degrees from vertical at mid crown.
- Branch angle by depth for the Wasatch species: none found, UNVERIFIED.

## Dead and broken trees

Standing dead share of stems over 12.7 cm, latest plots since 2009; share of the dead with a broken top:

| | subalpine fir | spruce | Douglas fir | white fir | limber pine | aspen | maple | oak |
|---|---|---|---|---|---|---|---|---|
| dead | .22 | .38 | .14 | .20 | .28 | .21 | .05 | .16 |
| broken, of the dead | .27 | .05 | .23 | .22 | .04 | .13 | .07 | .50 |

A broken subalpine fir keeps .14 / .35 / .83 of its height (10 / 50 / 90%). Among live trees 1 to 3% have lost their top.

## Which conifer where

Share of live stems over 12.7 cm in the seven Wasatch Front counties (195 plots; 4 above 2,800 m):

| m | subalpine fir | spruce | Douglas fir | white fir | aspen |
|---|---|---|---|---|---|
| 2,000 to 2,200 | 0 | 0 | .04 | .08 | .13 |
| 2,200 to 2,400 | .08 | .01 | .15 | .07 | .14 |
| 2,400 to 2,600 | .20 | 0 | .08 | .08 | .43 |
| 2,600 to 2,800 | .25 | 0 | .10 | .02 | .62 |
| over 2,800 | .45 | .12 | .01 | 0 | .42 |

## Asymmetry and lean

- Crown centres sit off the stem by about half a crown radius in broadleaf plots (1.18 and 0.93 m at radii of 2.3 and 1.4 m) and a third in conifer plots (0.71 and 0.36 m at 1.8 and 1.1 m), downslope in 3 of 4 plots, more than away from neighbours (Getzin and Wiegand 2007).
- Aspen crowns are one-sided toward the nearest edge of the stand (Beetle 1974, in GTR RM-119).
- The lone conifers of the lidar check do not lean downslope: mean offset -0.03 of a radius (slightly upslope) in a scatter of 0.16. So a downslope offset is worth building for broadleaf stands, not for lone conifers.

## What the engine had, and the effect

| constant | was | measured | what it looked like |
|---|---|---|---|
| subalpine fir outline at half crown | .39 near, .50 far | .80 | concave spikes near, cones far, a shape change at the handover |
| subalpine fir width over height, 18 m | .22 | .16 | tall firs 35% too wide |
| spruce width over height, 6.5 m | .25 | .44 | young spruce as thin as fir, species look alike |
| crown base by species | same for all | fir and spruce .10 to .15, Douglas fir .20 | same skirt on every conifer |
| sapling stem below ground (`shoots.rs`) | flare exp(0.3 m / 1.8 r) | | plates 5 to 6 m in radius, bare on slopes (bug, fixed) |
| dead conifers | 3% | 14 to 38% | stands too green and clean |
| Fremont trunk over height | .078 | .017, 90% .037 | 1.6 m trunk on a 20 m tree |
| narrowleaf trunk, crown base | .035, .30 | .022, .35 | trunks 1.6x too thick |
| box elder stem (2 stems), crown base | .028, .20 | .0185, .32 | stems 1.5x too thick |
| aspen crown base | .48 | .65 | crown a third too deep, bole too short |
| oak crown base | .03 | .40 inside clones | no stems visible under the clone |

## Sources

Burns and Honkala 1990 (Silvics); Crookston 2005 and Bechtold 2004 as coded in the ForestVegetationSimulator repository; Ferrarese et al. 2015; Weiskittel et al. 2007; Ishii and McDowell 2002; Getzin and Wiegand 2007; DeByle and Winokur 1985 (GTR RM-119); Flora of North America, Abies lasiocarpa; FIA DataMart, Utah.
