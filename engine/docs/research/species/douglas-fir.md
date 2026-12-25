# Rocky Mountain Douglas-fir (*Pseudotsuga menziesii* var. *glauca*, PSMEG) in the Wasatch

Written 2026-12-25 (sp-douglas-fir). Form in code: `layers/trees-conifer/src/forms/douglas_fir.rs`.
**M** measured (the source gives it), **D** derived (the sum is shown), **E** estimate (judgement). No render was made for this file.

## Method

- **FIA**: Utah tree table (`UT_TREE.zip`, `UT_COND.csv`, `UT_PLOT.csv`), live trees with a measured height, 12 Wasatch counties, 2,682 records. Percentiles are over records unless "per tree" (weighted by trees per acre). Crown width is not measured by FIA: it is the FVS Utah equation at each tree's own size (see `../crown-allometry.md`), so its spread is too small.
- **Lidar**: 1 m canopy heights of six tiles on Mount Olympus (UTM 12N 433 to 435 E, 4500 to 4501 N, 2013). A top is a 5 x 5 m maximum over 3 m. Radius is the mean of 16 rays until the canopy falls under 0.3 of the top or rises again. **Species are not separated**: under 7 m some tops are oak, maple, mahogany or juniper. Radii on cliffs are rough.
- **Photographs**: `ascent-11`, `-13`, `-16` in `/data/stw/refs/olympus` and one var. *glauca* stand in `/data/stw/refs/conifer-near`, looked at by eye. The species in the Olympus photographs is my reading, not a label.

## Size by stem class

10 / 50 / 90%:

| DBH (cm) | stems of 1,000 | height (m) | height / DBH | crown width / height | crown ratio, uncompacted | compacted / uncompacted | mark |
|---|---|---|---|---|---|---|---|
| 2.5 to 12.7 | 472 | 2.7 / 4.9 / 8.8 | 56 / 76 / 105 | .26 / .42 / .57 | .80 / .96 / .99 | too few (12) | M; width D |
| 12.7 to 25 | 265 | 7.9 / 11.6 / 16.5 | 47 / 64 / 86 | .21 / .29 / .42 | .50 / .80 / .95 | .47 / .74 / .91 | M; width D |
| 25 to 40 | 166 | 13.1 / 18.3 / 24.4 | 42 / 56 / 73 | .19 / .26 / .36 | .50 / .80 / .95 | .53 / .75 / .89 | M; width D |
| 40 to 60 | 80 | 16.2 / 21.9 / 28.0 | 34 / 47 / 61 | .20 / .27 / .38 | .51 / .85 / .95 | .60 / .80 / .94 | M; width D |
| over 60 | 17 | 17.5 / 24.4 / 31.4 | 22 / 34 / 48 | .22 / .32 / .43 | .72 / .90 / .98 | .64 / .83 / .90 | M; width D |

| quantity | value | mark, source |
|---|---|---|
| height of stems over 12.7 cm, per tree | 9.1 / 15.2 / 24.1 m | M, FIA |
| median height at a diameter | ln h = -0.1804 (ln d)^2 + 1.8306 ln d - 1.3136, residual SD 0.237 (d cm, h m) | D, fit to FIA |
| crown radius | exp(-1.0554) d^0.6312 h^-0.1001, residual SD 0.075 | D, fit to the FVS widths |
| open stands (basal area under 40 ft2/ac): height / DBH; crown ratio | 30 / 44 / 62; .85 / .95 / .99 | M, FIA |
| breast-height age 0 to 40 / 100 to 150 / 200 to 300 / over 300 years: median height | 7.2 / 20.4 / 22.6 / 16.6 m | M, FIA, 1,415 aged trees |
| the same: median DBH / height | .017 / .019 / .027 / .043 | M, FIA |
| height growth | 0.080 / 0.167 / 0.259 m a year | M, FIA, worked out by sp-white-fir |
| largest usual size, interior | 30 to 37 m, 38 to 102 cm at 200 to 300 years | M, [Silvics](https://research.fs.usda.gov/silvics/douglas-fir) |
| Utah elevation | 1,525 to 3,050 m; pure stands on north slopes 1,500 to 2,400 m | M, [FEIS](https://research.fs.usda.gov/feis/species-reviews/psemeng) |
| elevation of the FIA records, 10 / 50 / 90% | 2,073 / 2,408 / 2,713 m | M, FIA |
| aspect of stems over 12.7 cm | north .52, west .33, east .09, south .06 | M, FIA |

**Age shows in the stem, not in the height.** Past 200 years a tree stops growing up and keeps growing out: the same 17 m can be 85 years at 30 cm or over 300 years at 76 cm.

## Mount Olympus ledges

| quantity | 10 / 50 / 90% | mark |
|---|---|---|
| tops over 4 m, ground 45 degrees and steeper, above 2,300 m (14,504) | 4.5 / 7.4 / 14.6 m | M, lidar, all species |
| crown width / height, same tops | .21 / .37 / .65 | M, lidar, all species |
| the same, over 6 m and in the open (3,572) | .17 / .30 / .49 | M, lidar, all species |
| tops over 4 m, ground under 30 degrees, 2,300 to 2,560 m | 4.8 / 12.3 / 23.4 m | M, lidar, all species |

So ledge trees are half as tall as those on gentle ground, and **not wider for their height**: crooked and gappy, but slim.

## Crown and boughs

| quantity | value | mark, source |
|---|---|---|
| outline | z^0.2405 (1 - z)^0.558, widest at 0.30 of the crown | M, [Ferrarese et al. 2015](https://www.silvafennica.fi/article/1106), 30 trees, interior Northwest |
| crown with age | "narrow to broadly conic ... typically becomes flattened or irregular in age" | M, [Gymnosperm Database](https://conifers.org/pi/Pseudotsuga_menziesii.php) |
| share of old trees with a flat crown | not found; 500 of 1,000 over 60 cm used | E |
| branches, var. *glauca* | "level"; twigs slightly drooping; crown dense to sparse | M, [Gymnosperm Database](https://www.conifers.org/pi/Pseudotsuga_menziesii_glauca.php) |
| bough angle low in the crown | asymptote 92.2 - 7.3 (height / DBH, m per cm) = 88 degrees from the vertical, so 2 above level | D, coastal, [Weiskittel et al. 2007](https://research.fs.usda.gov/treesearch/29691), table 5 |
| bough angle at the top | 42 degrees above level | E, photographs |
| scatter of bough angle | residual SE 17 degrees; 13 used | M, coastal, same table; 13 is E |
| branches in a year's growth, whorl and between | at least 15 | M, coastal, same paper |
| inner crown radius without needles | about 0.3 of the radius at the base, near 0 at the top | D, read by eye off its figure 3 |
| holes and one-sided boughs | 1 - compacted / uncompacted = .26 of the crown's length | D, FIA |
| angle, whorl count or bough length for var. *glauca* itself | not found | |

## Damage, bark, needles, cones, colour

| quantity | value | mark, source |
|---|---|---|
| forked stem, by class from 12.7 cm | 12 / 156 / 185 / 286 of 1,000 | M, FIA code 90005; a lower bound, recorded only at over 10% timber loss |
| crook or sweep, by class | 31 / 258 / 276 / 265 of 1,000 | M, FIA code 90006, same bound |
| broken top, live trees | 26 / 13 / 12 / 0 of 1,000; keeps .45 / .72 / .91 of its height (32 trees) | M, FIA code 90001 |
| dead top, live trees | 18 / 34 / 16 / 41 of 1,000 | M, FIA code 90002 |
| dwarf mistletoe, rating 3 and up | 13 of 1,000 | M, FIA code 23023 |
| the same defects on ledges | crook 700, fork 250, dead top 120, broken 80, flat 300 of 1,000 | E |
| bark thickness, both sides | 13% of the diameter | M, Monserud in [FEIS](https://research.fs.usda.gov/feis/species-reviews/psemeng) |
| bark thickness, one side | 2.5 cm at 30 cm DBH, 6 cm at 60 cm | M, FEIS, northern Rockies; thicker than the line above |
| bark with age | smooth with resin blisters, then deeply furrowed and corky from about 40 years | M, FEIS |
| bark colour, var. *glauca* | "often rough and black", purplish grey with yellowish-buff fissures when younger | M, [Gymnosperm Database](https://www.conifers.org/pi/Pseudotsuga_menziesii_glauca.php) |
| furrow depth | 12 mm at 30 cm DBH | E |
| needle length; width | 10 to 30 mm (Gymnosperm Database), 15 to 35 mm (FEIS); 1.0 to 1.2 mm | M |
| needles per metre of twig | not found; the engine's 1,500 kept | |
| seed cones | 4 to 7 cm, hanging, bracts spreading or reflexed | M, FEIS and Gymnosperm Database |
| needle reflectance; transmittance | .067 / .090 / .035; .020 / .028 / .001 | E: mean of `needle_fir` and `needle_spruce` in `../measured-optics.md`; no spectrum of this species |
| stand from above | .031 / .030 / .018 | M, `canopy_douglas_fir`, three Yellowstone spectra |

## Against white fir

Agreed with sp-white-fir's note of 00:01: Douglas-fir is darker and less blue (needle blue over green .39 here, .71 there). It has boughs all along the stem, not one tier a year. Lower boughs sag and turn up, some twigs hang, and needles stand all round the twig. Its crown starts higher and holes show sky. Width is no cue.

Of the two, Douglas-fir is .73 of stems over 12.7 cm on north aspects, .77 on slopes of 60 to 90%, and .42 on slopes under 30% (M, FIA, per tree).

## Wiring

1. Copy `forms::douglas_fir::KIND` to `near.rs` `CONIFERS[0]` and to `shoots.rs` `habit(0)` and `specs()[0]`.
2. `map.rs`, `second`: white fir takes about half of the lower conifers today. FIA gives it .23 on slopes of 60 to 90% (31 to 42 degrees), .34 on 30 to 60%, .58 under 30% (17 degrees).
3. Optional: in `grow()`, take the boughs of species 0 from `douglas_fir::boughs(&tree_of(id, seed, site, stage, h_cm))` in place of the whorl loop. Variant 0 is `Pole`, 1 `Mature`, 2 `Old`, all `Site::Stand`; variant 3 is `Site::Ledge`. Each bough maps to `bough(.., b.az, b.up, b.len, low, b.r0, b.dead, ..)`; `sag`, `lift` and `bare` already include height and length: `shoots.rs` `bough` must use them as given, not multiply by `low * heavy` again.

## Tests and limits

`rustc --edition 2024 -O --test douglas_fir.rs`: 11 of 11 pass (pod 5, 00:12). Five wrong values put in on purpose (the engine's old base angle of -12, a cone outline, ledge crowns 1.1 wide, no holes, greener needles) each fail at least one test.

- Heights, slenderness and widths are held to the FIA percentiles within 18 to 20%, not closer.
- Ledge crowns are the fitted stand radius times 0.80, chosen to meet the lidar median (.37). Their spread is narrower than the lidar's (.26 to .50 against .21 to .65).
- Near and far colour agree within 2% because wood share, twig share and light left after shadow were fitted to the measured stand: three values for three channels. That is consistency, not evidence.
- The pinned checksum of the discrete values was made on one machine. A second machine has not confirmed it.
- `boughs` is not wired and not rendered. Its cost in shoots is not known.
