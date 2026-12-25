# Ground shaped by late snow (form-nivation, 2026-12-25)

Code: `layers/terrain/src/landforms/nivation.rs`. Applies to soil and rubble above about 2,600 m where snow lies into June.
Tags: **[M]** measured here, **[P]** read in the paper, **[E]** estimate.

## The process
A lingering patch wets the ground under it and keeps it near freezing. Meltwater carries fines away over the floor, the upper
edge is undercut, rubble that slides over the patch piles up at its foot, and the soaked soil below creeps.

## Numbers
- **Hollow section [P]:** ten hollows on Hart Mountain, Oregon, 2,165 to 2,395 m ([Rademacher 1980](https://ir.library.oregonstate.edu/downloads/12579w13n?locale=en),
  thesis, tables II, V and appendix I): back = 2.39 + 1.09 x hill, floor = -4.54 + 0.98 x hill (degrees). At a 25 degree hill: back 29.6, floor 20.0.
  Length along the fall 46 to 126 m (median 54), width 46 to 864 m (median 148), most wider than long. All face 36 to 160 degrees (lee, east).
  So "flat floor" means 5 degrees flatter than the hill, not level.
- **The same in the high Wasatch [M]:** breaks of slope with hollow ground across the fall, 1 m lidar (USGS 3DEP 2020, x43y450 and x44y450), above 2,600 m, rock left out:

  | Hill (degrees) | n | back 10 m above | floor 10 m below |
  |---|---|---|---|
  | 12.2 | 118 | 20.7 | 5.7 |
  | 18.7 | 172 | 25.0 | 12.7 |
  | 24.8 | 198 | 29.5 | 19.9 |
  | 30.4 | 152 | 34.3 | 26.8 |

  Hart Mountain's lines give 29.4 and 19.8 at 24.8 degrees. The finder also picks up roads, moraines and gully edges (seen in the pictures), and
  its threshold sets part of the angle, so this supports the section but does not count nivation hollows.
- **Aspect [M]:** 32 m cells of fit squares, median RMS of 8 m blocks inside 16 m, north against south faces: 15 to 25 degrees 0.33 against 0.16 m at
  2,600 to 2,900 m (425 and 88 cells) and 0.33 against 0.27 m at 2,200 to 2,600 m; 25 to 35 degrees 0.28 against 0.17 and 0.28 against 0.23 m.
  North is rougher and the gap grows with height. Rock and ice history differ between the sides too, so snow is not proven to be the cause.
  East faces are not rougher than west faces.
- **Slope [M]:** north faces above 2,900 m: 0.65, 0.46, 0.26 m at 4 to 15, 15 to 25, 25 to 35 degrees.
- **When snow leaves [M]:** `docs/research/snowline-wasatch.md` on `swarm/scout-snowline`, section 2. `melt_day` fits it within 10 days at six heights and four sides.
- **Lobes [P]:** risers 0.2 to 2 m, treads 2 to 50 m ([Matsuoka 2001](https://repository.geologyscience.ru/server/api/core/bitstreams/9eaac931-0e5b-4cef-b454-294bda537639/content), section 6); his Front Range sites lie on 5 to 18 degrees.
- **Ramparts [P]:** single ridge, under 300 m long, crest less than 30 to 70 m from the cliff foot
  ([Hedding, thesis](https://repository.up.ac.za/server/api/core/bitstreams/3317e817-9b52-42fe-950c-bec38ae7a193/content), table 2.4.1, after Hedding et al. 2007). Our ridges are at most about 1 m high **[E]**.
- **Sorted ground [P]:** well-developed sorted polygons on Uinta summits above the ice limit, sites over 3,500 m, largely inactive (lichen on the
  stones, plants in the middle): [Munroe et al., Geoderma](https://par.nsf.gov/servlets/purl/10223179). Their size was not in what I could open: 4 m is **[E]**.
  Matsuoka gives stripe spacing over 2 m where annual frost rules. **For the Wasatch I found no published stripes, circles or lobes**, so nets start at 3,300 to 3,500 m on under 18 degrees.

## Generator
Hollows on levels 18 and 19 (each fades in at its own melt date), a ridge at the lip of one in six under walls, lobes on level 19, nets on level 21, lumps on
levels 19 to 21 in patches, held off the hollow floors. Hash stream 5376 on. The real hollows are longer than a level-18 cell; a longer one cannot keep the
cell's mean, so ours are 15 to 40 m. Up to 45 hashes and about 60 square roots per call, 1.0 to 1.7 us on a quiet pod.

## Held-out windows [M]
Six windows of 128 m in test squares, relief laid on the 32 m surface. Margins were set before the first run: slopes 3 degrees (6 at 99%), octaves 0.65 to 1.4.

| | 10% | 25% | 50% | 75% | 90% | 99% |
|---|---|---|---|---|---|---|
| Slope error, degrees | -1.2 | -1.1 | -1.5 | -1.1 | -0.3 | -0.4 |

| Blocks | 1 m | 2 m | 4 m | 8 m |
|---|---|---|---|---|
| Relief, share of the survey | 0.91 | 0.87 | 0.86 | 0.73 |

Single windows miss by more: 443968 4495008 (moraine ground) has 0.4 of the survey at 8 m, 439855 4493984 (smooth talus, 27 degrees) 1.2 to 1.8 times too much.
Breaks of slope on six fit windows (one step before the last lump shape): 457 per km2 against 339, back +6.4 and floor -6.4 degrees against the hill where the survey has +5.0 and -5.0.
The test windows were run six times. Between runs I changed the slope law of the lumps (from the table above) and the number of hollows (fit windows
had shown the same shortfall), so they are no longer fully blind.

## Tried
- Lobes in every cell on levels 19 and 20: contour ripples over the whole hill, octaves twice too strong. Now one cell in four, level 19 only.
- Ridges with troughs on both sides (zero mean by shape): worm-like triple stripes. Now a plain ridge, and the cell mean takes care of the rest.
- Hollows alone with even lumps: right spectrum, but the ground looked like dimpled metal. Patches of heaved and quiet ground fixed it.
- Few tall round lumps: warts. Now longer and less skewed.
- Nets stretched beyond the reach of their cells: 5 cm steps, found by `landform-contract`.

## Would prove it wrong
Meadow and rubble ground above 2,900 m on north and south faces of the same rock with equal relief; or field sections of Wasatch hollows with level floors.

## Picture
`form-nivation-01.jpg` (scratch folder of the swarm, 256 m test windows: lidar, ours, coarse). Ours reads as heaved alpine soil, single hollows are hard to pick out,
and the benches and lines over 60 m long that the lidar shows are missing: a form that keeps the mean of a 32 m cell cannot make them.
