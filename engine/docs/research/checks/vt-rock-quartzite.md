# Second check: tintic, mutual, big-cottonwood, ophir, limestones

Lane vt-rock-quartzite, 2026-12-25. Forms and tables read from `origin/swarm/rock-*`; col-rocks' copies are equal to them except the import line.
At this time the engine draws only `formation_tone` from these rows, so nothing below changes a picture until the forms are wired.

## Wrong or missing, worst first (all sent to col-rocks)

1. **Big Cottonwood, contact table `OLYMPUS`: the argillite under the Mutual is missing.** The form has quartzite from -230 to +30 m.
   In the UGS polygons the base of the Mutual touches argillite (Zbcs) over 1,348 m and quartzite over 0 m between 1,200 m west and 800 m east
   of the summit, and the unit text of Zm names "the argillite unit". On 1 m lidar every one of 130 strips of 10 m along strike
   (800 m west to 500 m east) crosses it. It bends by about 130 m against the engine's plane, so the lane's majority vote over 800 m of strike hid it.

   | metres along strike toward 70.1 | -800 | -600 | -400 | -200 | 0 | 50 | 200 | 400 | 500 |
   |---|---|---|---|---|---|---|---|---|---|
   | centre of the band, m on the engine's bed normal | -90 | -59 | -25 | +7 | +46 | +39 | +21 | -5 | -3 |

   With a band of 12 m to each side the map agreement for -200 < s < 320 m goes from 0.878 to 0.919, and argillite found from 0 to 53 %.
   (The centre line was fitted to the same map it is scored on.)
2. **Limestones, `BLOCK_RATIO` [0.57, 0.19]: should be [0.62, 0.31].** Verdian 2021, table 2, 11 sites with all axes: short over long 0.31 (0.22 to 0.41),
   short over joint spacing 0.69 in the median, not 0.48. The text's "smaller offset (52 %)" was probably read as 52 % smaller.
3. **Ophir and limestones: another hash.** Their `pcg3d` shifts after both rounds, procgen-core's (CPU and Slang) after the first only.
   ophir.rs says "as in the shaders". A shader port would choose other chips and beds than the CPU. With the right hash all their tests pass (run).
4. **Big Cottonwood quartzite is too bright beside the Tintic:** 1.25 times by the rows, 1.00 by the June albedo in `formation_table.rs`. Mutual 0.95 against 0.83.
   The coating shares are uncounted estimates; with the Tintic's shares the two agree within 1 %.
5. **Gardison beds.** The map of Neffs Canyon says "medium- to very thick bedded"; the form follows the Cottonwoods' "mostly less than a foot thick".
   The table does not mention the conflict.
6. **Mutual pebbles** are taken from the Sheeprock Mountains. PP 201 p. 9 has a local description: mostly red shale, up to a quarter of an inch.
7. **Dips.** Ophir: four symbols lie on the shale itself, mean 44.7 toward 333.2 (row 47.4, 342.5 from the Tintic; the table says not measured).
   Gardison: five symbols, 39.6 toward 323.3 (row 44, 330).
8. **Tintic, small.** "About 240 m east of Alta": the source measured it on the divide between the two Cottonwoods, half a mile east of the Monte Cristo shaft.
   The form has no shale partings, though its table lists them (6 to 76 mm, upper part).

## Confirmed at the source

| table | values |
|---|---|
| Tintic | 300 to 400 m, colour words, "thin to thick bedded", cross-beds (UGS unit text); 800 ft, orange hue, rusty pits, base pebbles 2 and 5 in (PP 201 p. 10, 11); strata 6 in to 5 ft, partings 1/4 to 3 in, 95 % milky quartz (PP 361); dip 47.4 toward 342.5 from 10 symbols (recomputed); block 1.37, 0.62, 0.31 (recomputed from table 2) |
| Mutual | unit text word for word, 250 to 365 m; 0 to 1,200 ft and the shale colours (CR 93-1 fig. 2); 16 symbols, 43.1 toward 346.5 (recomputed) |
| Big Cottonwood | 4,880 m; foresets to about 25 deg; green 1 m between 4 to 6 m of purple; ripples, mud cracks, laminae, 25 or more pairs (CR 93-1 p. 5 to 8); logs 91-13, 91-16, 91-17: lengths, the partings and ribs I could read; areas 11.6 and 8.7 km2; dips 47.7/358 (12) and 33.2/45 (9); lower canyon 55.5/69 (7) against the table's 57.9/71 (8) |
| Ophir | 420 ft, 240 and 80 ft, colour words, laminae 2 in apart, thin slabs (PP 201 p. 12 to 14); pencils 1/4 to 1/2 in by 2 to 4 in (PP 361 p. 22); 50 to 75 m (UGS unit text) |
| Limestones | Deseret 900 and 950 ft, Madison 450 ft and "less than a foot", crinoidal bed 10 to 110 ft, brownish chert (PP 201); Maxfield beds against the two sections; 150 to 275, 100 to 180, 0 to 20 m (UGS); chert up to 30 % (PP 361); Deseret dip 54.3/330 (4) near the row |
| Colour | all 13 Munsell conversions I repeated agree to 0.001; derived mixtures of Tintic, Mutual and Big Cottonwood repeat; every mean lies inside the range of `measured-optics.md` for its rock |

## Tests

38 of 38 pass on pod 4 with plain rustc (tintic 7, mutual 6, big_cottonwood 8, ophir 10, limestones 7).
- Held to a source or a survey: Mutual ribs, Big Cottonwood packages and runs, Ophir members and pencils, limestone thicknesses and chert, Tintic base plane.
- Held to the table's own estimate: bed thickness of Tintic and Mutual, all coating shares, joints, roughness.
- Held to the form's own output: limestone bed percentiles and colours, Ophir block (the first is said in its table).
- Loose: Big Cottonwood argillite between ribs comes out at 5.5 m against 3.9 m measured and passes because 60 % is allowed; the parting median is 1.00 against 0.85 m.
- No test compares `OLYMPUS` with the map; it repeats the constants. That is why point 1 went unseen.

## Could not open

Geolex (403): the Tintic's 0.013 to 1.8 m and the Ophir member summary there. Circular 296 (403). Too large for the web tool and not reachable from the pod: B-63 (Sheeprock),
OFR-687 and M-285 as booklets (the same unit texts were read from the UGS map service), OFR-767, M-200, RI-228. Not tried: Kohlmann's thesis, GQ-241, PI-87, the karst book.
Not repeated: slopes, relief, air photo ratios, package percentiles.
