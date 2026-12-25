# End-to-end test of the landforms (for ADR 0350)

2026-12-25, form-port-water. Code: `tools/landform-e2e/`. Numbers per window: `tools/landform-e2e/result-2026-12-25/`.

**In plain words: we hid the 1 m survey and rebuilt the ground from 30 m heights. In 11 of 12 places the engine's simple noise came closer to the roughness of the real ground than all 28 landforms together.**

| Factor off (1.00 = as rough as the lidar) | 30 m alone | noise, engine today | landforms | landforms win | noise / landforms, 95% over windows |
|---|---|---|---|---|---|
| start: lidar averaged to 34 m | 4.82 | **1.84** | 2.62 | 1 of 12 | 0.70 (0.62 to 0.80) |
| start: real Copernicus 30 m | 3.50 | **1.68** | 2.27 | 1 of 12 | 0.74 (0.65 to 0.83) |
| control: lidar of another window of the same zone | | 1.55 | | | |

| Start lidar 34 m, by zone | noise | landforms | control |
|---|---|---|---|
| valley front | 2.60 | 3.19 | 1.42 |
| foothills | 1.38 | 2.23 | 1.45 |
| high mountains | 1.73 | 2.54 | 1.81 |

In the foothills and the high mountains the noise is already as close as another real place of the same zone, so this score has little room left there. The valley front has room.

- The landforms are too smooth: slope and curvature are 0.25 to 0.36 of the lidar's at 2 m, 0.35 to 0.40 at 9 m, 0.5 at 35 m. The noise: 0.52 to 0.67.
- Ratio of across to along the fall (1 is right): noise 0.95, landforms 1.18 (lidar start); 0.93 and 1.09 (Copernicus start).
- Copernicus' own 34 m means are 3.80 m RMS off after the window's median offset: 4.38 m where the land cover map says forest, 3.44 m in the open. It stands 2.4 m above the lidar in forest and 1.2 m below in the open. Without the extra error of forest cells the RMS would be 3.44 m: tree tops explain at most about 18% of the squared error. Forest here also lies on steeper ground, which was not separated.

## Method

12 windows of 550 m, 4 per zone, on `test` squares by sha256 of a fixed seed. Windows and score rule were committed before any score (525951811), the order of work too (89f75484f); no window was dropped. Factor off = exp(mean |ln(built / lidar)|) over RMS slope and curvature, along and across the fall, at 2, 4, 9, 18 and 35 m. Truth: v4 level-23 pages (1.1 m, made from the 1 m lidar). Blend and mean removal copied from form-sum's `mod.rs`, four places per cell, fields from form-place, no rock map (as `terrain-landforms`). Generators as committed at 00:56; badlands, faults and springs were not committed yet.

## Limits

- The score sees strength and direction, not whether a shape looks right. The hillshades show faults on both sides: orange peel in the noise; fish-scale stamps, fingerprint rings and scratches in the landforms. No blind verdict was made.
- The noise plays at home: its strength was fitted to the RMS height per octave of steep lidar windows of this same range (research 05).
- Two of the four front windows are 95% and 99% built over; the landforms' one win is one of them. All four foothill windows lie in the Oquirrhs.
- 12 windows. The interval is a bootstrap over windows.

## Suspected cause, NOT proven

Today's rule is `sum(w raw) / max(1, sum w)`. The sum of the printed weights is 2.1 to 4.1 in the 12 windows, so relief is divided by that much, while the share of ground with a landform is 0.98 to 1.00, which removes the noise. Forms that are nearly silent (benches: weight 0.92, 0.05 m) take part in the division.

### The one test

That the rule shrinks relief is arithmetic: at a place it divides by `max(1, sum w)`. Comparing forms alone with forms blended would confirm that whatever the true cause is. The open question is whether the relief **before** the division is as strong as the ground. So:

- 12 `fit` windows, drawn as above (`E2E_SPLIT=fit`), start A, no noise. Per octave (1 to 18 m blocks), RMS after each cell's mean is out: `L` lidar, `U` undivided sum of `w raw`, `T` today's rule, `P` = root of the sum over forms of the squared RMS of each `w raw` alone at its own weight (full weight would draw forms where they do not belong).
- **Proven** if `U / L` lies in 0.8 to 1.25 and `T / L` below 0.6, in the median over windows, in at least 4 of the 5 octaves.
- **Refuted** if `U / L` is below 0.8 in at least 2 octaves: the forms are too quiet themselves, and no blend can cure it.
- Anything else: the rule is part of the cause; `U / L` says how much remains.
- `P / U` tells whether the forms are independent (1). Only then does the root-of-the-sum-of-squares rule fit. It is a second question: that rule returns a weighted mean strength, so silent forms still dilute it, and it can fail even when the cause is proven.

### Blends, all untested

- A, energy kept: `sum(w raw) / max(1, sqrt(sum w^2))`.
- B, strongest form leads: weights `w^4`, then A.
- C, today's rule with only cirques, fans, moraines, playa, rivers and taluscones; noise where their weights do not reach 1.
- D, A with the noise kept in the share `1 - max w`.
- E, a stack in a fixed order: noise lowest, then ground cover (creep, scree, fans, moraines), then what is cut into it or laid on it, each `w raw + (1 - w) below` (asked for by landslides and flatirons).

A to D are in `e2e.rs` (`E2E_BLEND`) and compile; no number came from them. E is not written. Choose on `fit` squares, then confirm once on the 12 test windows.

## Tried

- 2026-12-25: all 28 generators through today's rule: loses to the noise, 1 of 12 windows won. One place per cell instead of four gives the same picture (2.60 against 2.62).
