# Mule's ears and common sunflower

*Wyethia amplexicaulis* (WYAM) and *Helianthus annuus*, wild form (HEAN3). Form: [`layers/flowers/src/forms/mules_ear_sunflower.rs`](../../../layers/flowers/src/forms/mules_ear_sunflower.rs). Written 2026-12-25.

**Measured**: the source gives it. **Derived**: computed here from measured values. **Estimate**: our judgement. "Not found" stays that way until somebody finds it. The Flora of North America, Jepson eFlora and SEINet pages refused automated reading, so nothing is cited from them.

## What the eye should see

Mule's ears: patches of tall, shining, dark green leaves that stand almost upright and close the ground at knee height. Each stem carries large leaves right up to the flowers and one to four heads. The rays point up and out, so a head is a cup open to the sky, not a flat disc turned to the viewer. In bloom from early May at 1,500 m to late June at 2,700 m, brown and crisp in July. No arrow-shaped leaf bases and no grey: that is balsamroot, which flowers about four weeks earlier on drier ground.

Common sunflower: a rough, branched annual, knee to head high, on bare and disturbed ground of the valley floor and the lowest foothills. Many heads of 6 to 10 cm with a dark brown disc on long bare stalks, heart-shaped dull leaves below. In bloom from August to October, when everything round it is straw. The engine does not draw it.

## Mule's ears

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Height | to 80 cm; 30 to 61 cm; mostly 25 to 50 cm, rarely 100 | measured | [1]; [2]; [3] |
| Basal leaf length | 20 to 40 cm; mostly 15 to 30 cm, at times 40 | measured | [1]; [3] |
| Basal leaf width | 5 to 15 cm | measured | [1] |
| Width over length | 0.26 to 0.36 | estimate | photos [4] |
| Leaf angle above the ground | 55 to 80 degrees | estimate | photos [4] |
| Leaves on the flowering stem | alternate, smaller than the basal ones | measured | [2] (alternate), rest photos |
| Their number and length | 4 to 7; 9 to 20 cm, the lower ones longer | estimate | photos [4] |
| Heads per plant | mostly 2 to 8, some 1 | measured | [3] |
| Heads per stem | "solitary" in one source, "several, the central one largest" in another; ours 1 to 4 | measured, in conflict | [2]; [5]; photos show both |
| Flowering stems per plant | not found; 0 to 7 | estimate | from the heads per plant |
| Basal leaves per plant | not found; 3 to 16 | estimate | photos [4] |
| Head width | up to 10 cm | measured | [2] |
| Rays | 8 to 21, at times 25, each 25 to 60 mm | measured | [3] |
| Lift of the rays above flat | 20 to 55 degrees | estimate | photos [4] |
| Involucre | 15 to 30 mm | measured | [3] |
| Leaf surface | glossy, thin coat of resin | measured | [3], [2] |
| Plants per m^2 | not found; 5 in a patch, which hides about half the ground | estimate | photos show closed patches |
| Cover share, forest plots in our own data | 3.5 % (BpS 10120), 0.3 % (BpS 10110) | measured | `layers/ecology/data/composition.csv` |
| Stands | dense, nearly pure, most of all on heavy clay | measured | [1] |
| Elevation | 1,360 to 3,300 m; up to 2,740 m | measured | [1]; [2] |
| Utah and Wasatch flowering records | 1,291 to 2,877 m, middle 95 % 1,381 to 2,758 m | measured | [4] |
| Growth starts; bloom; dry | March or April; April to June; July | measured | [1] |
| Leaf days at 1,500 m: first, full, half dry, gone | 85, 125, 190, 250 | derived from the row above; last is an estimate | |

## Common sunflower

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Height | 28 to 200 cm and more, mostly from 80; 45 to 240 cm; 60 to 300 cm | measured | [6]; [7]; [8] |
| Habit | one to several stems, spreading branches over most of the plant | measured | [6] |
| Stem | 8 to 20 mm thick, rough, at times reddish near the top | measured | [6] |
| Leaf blade | 5 to 24 cm by 3 to 18 cm, broad egg shape to triangle, often heart-shaped base | measured | [6] |
| Leaf stalk | 0.5 to 1.0 of the blade | measured | [6] |
| Leaf arrangement | first 1 to 3 pairs opposite, then alternate | measured | [8] |
| Heads per plant | 1 to 12; mean 38 without competition | measured | [8] |
| Heads per plant, ours | 1 to 25, mean about 8 | estimate | between the two values above |
| Head width | 6 to 10 cm | measured | [6] |
| Rays | 15 to 21; another source 20 to 40, crop included | measured | [6]; [8] |
| Bare stalk under a head | 5 to 35 cm | measured | [6] |
| Disc over head width | 0.30 | estimate | photos [4] |
| Plants per m^2 | not found for Utah; 1.0 in a patch | estimate | |
| Cover share, sagebrush plots in our own data | 1 % (BpS 10810) | measured | `composition.csv` |
| Wasatch flowering records | 1,278 to 2,343 m, middle 95 % 1,282 to 1,904 m | measured | [4] |
| Ground | disturbed and low ground, old fields, roadsides, railroad edges, prairie | measured | [7] |
| Emergence | late April to early June, northern Great Plains | measured | [8] |
| Leaf days at 1,500 m: first, full, half dry, gone | 130, 190, 285, 330 | estimate, first from the row above | |
| Dead stalks in winter | stand, bare, with dark heads | estimate | |

## Bloom dates

Research-grade iNaturalist records marked as in flower [4], positions within 1 km. `tools/bloom_records.py` on branch `swarm/sp-balsamroot-lupine` does the same for positions within 200 m.

| | Mule's ears (39.5 to 42.2 N) | Sunflower (40.2 to 41.8 N) |
|---|---|---|
| Records | 25 (2 left out of the fit) | 198 (1 left out) |
| Days later per 100 m, fit (95 %) | 3.25 (2.15 to 4.43) | -0.8 (-3.4 to 1.5): no climb found |
| Day at 1,500 m, 2.5 / 10 / 25 / 50 / 75 / 90 / 97.5 % | 127 / 133 / 136 / **144** / 152 / 157 / 168 | 182 / 216 / 231 / **249** / 270 / 292 / 330 |
| Middle of the engine's bloom today | 161 | not drawn |
| New entry | 127, 137, 152, 166 | 198, 224, 274, 300 |

Mule's ears is thin evidence: 25 records. With the stricter 200 m rule in a smaller box 17 records give 143, so the two agree. The slope matches the engine's 3.3 days per 100 m.

## Colour

No measured spectrum of either plant was found. Medians of linear pixel ratios in 20 photos each [4]; camera tone and white balance are unknown, so only ratios are used.

| | Photos | Entry |
|---|---|---|
| Mule's ears leaf, R/G and B/G | 0.74, 0.25 | 0.72, 0.37 (engine's `GREEN` kept; G/R 1.39 is inside the measured 1.2 to 1.6 for one leaf) |
| Mule's ears ray, G/R | 0.59 | 0.58 (kept) |
| Sunflower leaf, R/G and B/G | 0.80, 0.48 | 0.80, 0.48, level from cottonwood leaf in [measured-optics.md](../measured-optics.md) |
| Sunflower ray, G/R | 0.66 | 0.66 |
| Sunflower disc | dark brown | 0.050 / 0.026 / 0.014, estimate |

Withered leaf: `litter_broadleaf`, 0.227 / 0.157 / 0.096, measured on other species.
