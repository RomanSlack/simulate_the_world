# Spike S5b: conifer realism score and the first climb

Layer spec: [layers/trees-conifer/README.md](../../layers/trees-conifer/README.md). Starts from S5 ([spikes/s5-tree-growth](../s5-tree-growth/README.md)), copied as a standalone cargo project. With every switch off, S5b reproduces S5 bit for bit (same BLAKE3 for the 80-year tree, `b509713f...`).

Question: S5's grown subalpine fir is "too sparse and regular; no needles, bark, cones, reiteration, damage, dead branches". Can we define a realism score that measures that against published measurements and licensed photos, and climb it one change at a time?

## The score

`score.py` computes `tree_realism` in 0 to 100 for 4 open-grown 80-year subalpine firs (addresses 7 to 10), two orthographic side views each. Per metric, s = 100 / (1 + d) with d >= 0 a distance in units of the reference's own spread; the score is the weighted mean of three groups.

**A. Architecture vs published measurements (weight 0.4).** Measured on the grown structure (`src/arch.rs`), compared with ranges in [targets.json](targets.json); d = 0 inside the range, else the distance to the nearest bound divided by the range width. Only metrics whose central value is published are scored:

| Metric | Published value | Range | Source |
|---|---|---|---|
| height / FVS-UT height at the tree's DBH | HT(ft) = 4.5 + exp(4.4717 - 6.7387 / (DBH_in + 1)) | 0.75 to 1.10 | FVS Utah variant overview (2021) |
| crown diameter / Bechtold LCW at DBH | LCW(ft) = 3.9629 + 0.6469 D(in), CV 26% | 0.74 to 1.50 | Bechtold 2004 |
| total needle area / DBH^2 (m^2 / cm^2) | 0.343, total / projected = 3.21 | 0.24 to 0.45 | Kaufmann, Edminster and Troendle 1982 |
| live crown ratio | open-grown AF keep branches to the ground | 0.90 to 1.00 | FEIS (Uchytil 1991) |
| insertion angle of live first-order branches, mid crown | "whorled at right angles to axis" | 75 to 105 degrees | FNA vol. 2 (Hunt 1993) |

Band widths beyond the published CV are judgment and say so in `targets.json`. Unscored diagnostics (no published value found): branches per whorl, detrended interannual CV of leader growth, fraction of dead branches in the lower third, stems at breast height.

**S. Silhouette and gap fraction vs licensed photos (weight 0.4) and I. image statistics (weight 0.2).** `silhouette.py` turns each photo and each render into a tree mask normalised to a tree height of 512 px (photos: Otsu threshold on luminance inside the annotated crop, area-averaged to 512 px, then >= 0.5; renders: point-sampled coverage at 2048 px, box-averaged 4x4, then >= 0.5, so thin needles and twigs count in proportion to their width as in a camera pixel). From the mask: crown width / height, width profile at 10 heights, gap fraction inside the row envelope for the lower, middle and upper third, silhouette centroid height, fill ratio (S); boundary box-counting dimension and the radially averaged power spectrum slope (I). d = |sim - median| / (1.4826 MAD), floored per metric, against the **tune** photos; every third photo of the manifest is **held out** and only reported.

References: licensed photos (CC BY, CC BY-SA, CC0, public domain) from Wikimedia Commons, stored under `$STW_DATA/bench/refs/heldout/trees-conifer/` (symlinked from the gitignored `bench/references/heldout/trees-conifer`), never in git or the gallery. Licences and annotations: [references-manifest.json](references-manifest.json).

**Cost.** Grow time per tree is recorded per run (CPU, one tree per stand, the machine's load average logged); the layer budget is <= 1 s per cold 80-year replay.

## Rerun

```sh
cd spikes/s5b-conifer-realism
./run.sh base:e00-base needles,ret,dead,reit:my-try        # grow 4 trees, measure, render (out/measure/<tag>)
./run.sh --quick needles:quick-try                         # 2 trees
/data/stw/.venv/bin/python score.py refs                   # once: segment reference photos (needs $STW_DATA refs)
/data/stw/.venv/bin/python score.py score my-try           # print the score
/data/stw/.venv/bin/python score.py score my-try --log "hypothesis" --verdict kept --baseline e00-base   # append to experiments.jsonl
/data/stw/.venv/bin/python sheet.py out.jpg e00-base:base my-try:mine                                  # contact sheet of renders
CARGO_TARGET_DIR=/data/stw/cargo-target/s5b cargo test --release                                        # replay exactness incl. all switches
```

Switches (`Cfg` in `src/lib.rs`): `needles` (render-time needles, needle-model leaf area), `ret` (needle retention 14 years), `dead` (starved branches die in place and fall in pieces), `reit` (latent buds on old wood refoliate the interior where light allows), `weather` (stand-wide AR(1) growth factor per year), `damage` (leader loss, replacement by one or two laterals), `crown` (bud break per order 1000/950/900/750 instead of 1000/900/700/450 per mille). `S5B_SEEDS=2` grows a disjoint set of trees (addresses 21 to 24) for noise checks.

## References used

From Wikimedia Commons on 2026-12-10, 546 files were screened and 14 photos downloaded: 10 subalpine fir and 4 Engelmann spruce. After viewing the masks, 8 were excluded because a forest, mountain or ground background merges with the crown, so their statistics would measure the background (the reason for each is in the manifest). That leaves 6:

- **tune:** abla-01, abla-08, abla-10, pien-01
- **holdout:** abla-03, abla-09

Segmentation: Otsu threshold on luminance, minus blue-dominant pixels (dark zenith sky), clipped to the annotated crown extent plus 3% of the tree height.

## Results

Four 80-year open-grown subalpine firs (addresses 7 to 10). Exact values are in [experiments.jsonl](experiments.jsonl). Each change after the baseline is applied on top of the best so far: needles on its own, everything else on top of `ret`.

| # | Change | Tune | Holdout | A | S | I | Verdict |
|---|---|---|---|---|---|---|---|
| e00 | S5 baseline | 63.1 | 65.5 | 97.7 | 37.2 | 45.8 | baseline |
| e01 | explicit needles (20 x 1.4 mm, 12 per cm) | 60.6 | 62.3 | 93.7 | 35.4 | 44.7 | reverted |
| e02 | needle retention 10 to 14 years | **66.0** | 64.1 | 100 | 39.9 | 50.1 | **kept** |
| e03 | + dead branches persist and fall in pieces | 64.8 | 64.6 | 100 | 39.8 | 44.4 | reverted |
| e04 | + reiteration from latent buds | 63.9 | 66.0 | 100 | 37.1 | 45.5 | reverted |
| e05 | + weather (AR(1) growth factor) | 64.6 | 62.6 | 100 | 37.1 | 48.7 | reverted |
| e06 | + leader loss and forks | 62.9 | 61.9 | 100 | 32.7 | 49.2 | reverted |
| e07 | + denser bud break in orders 2 and 3 (`crown`) | 62.8 | 64.5 | 100 | 39.8 | 34.3 | reverted |

**Noise.** A disjoint set of trees (`S5B_SEEDS=2`) scored 63.6 for the baseline, 60.9 with needles and 65.0 with `ret`. Seed noise on the tune score is therefore about 0.5 points, and both the needles drop and the `ret` gain reproduce. The holdout is only 2 photos, so its noise is about plus or minus 2. `ret` scores +2.9 on tune and -1.4 on holdout; on seed set 2 it scores +1.3 and +0.05.

**Final (e02-ret): tune 63.1 to 66.0 (+2.9), holdout 65.5 to 64.1 (-1.4).** The climb is small and does not yet generalise to the held-out photos.

## What the score says

- **Architecture is nearly right; silhouette is not.** Group A was already 97.7 at baseline. Height, crown width, crown ratio and branch angle all fall inside their published ranges. The one miss was leaf area: 0.21 against Kaufmann et al.'s 0.24 to 0.45 m2/cm2. `ret` raises it to 0.246, which is still at the low end (the median is 0.343).
- **Crown density is the main deficit.** In every variant:

  | Metric | Variants | Tune median |
  |---|---|---|
  | Gap fraction inside the crown envelope | 0.59 to 0.63 | 0.28 (lower third), 0.42 (mid), 0.40 (upper) |
  | Fill ratio | 0.37 to 0.40 | 0.66 |
  | Boundary dimension | 1.47 to 1.52 (rendered crown edge is smoother) | 1.66 |

  Together these account for about 30 of the 34 missing points.
- **No change tried moves density.** Denser bud break (e07), reiteration (e04) and retention (e02) all add foliage, but the light model then sheds whatever that foliage shades, and the gap fraction stays near 0.6. The gallery crops (`280-trees-s5b-crown-crops.jpg`) show this. Foliage sits only on the outer 30 to 50 cm of each limb, and there is sky between whorls along long bare limbs. In photos, the sprays of successive whorls overlap.
- **Some changes the score cannot judge yet.** Three changes look more tree-like by eye, but the score has no sourced target to reward them:

  | Change | What it does |
  |---|---|
  | Dead branches (e03) | lower-third dead fraction 0 to 0.48 |
  | Weather (e05) | detrended leader increment CV 0.03 to 0.26, so whorl spacing becomes irregular |
  | Damage (e06) | forks and crooked stems |

  Thin dead twigs also vanish under the 0.5 coverage threshold at 512 px. Leader loss at 2% per year forked more stems than the six open-grown photos show. Each change needs its own published metric (dead-branch persistence, whorl-spacing CV, fork frequency) before it can be climbed. That does not make the changes wrong.

## Limits

- **Few photos.** Only 6 are usable (4 tune, 2 holdout), so groups S and I are coarse. More clean single-tree side views are the first thing to add (`trees-conifer-0007`).
- **Mask method.** Photo masks are luminance plus Otsu. Snow, bright bark and backlit foliage would break them. Annotations were read by eye and are good to about 20 to 40 px.
- **Pooled species.** Spruce photos are pooled with fir. Spruce crowns are denser, so the density target may be slightly too high for fir.
- **Renders differ from photos.** The renders are orthographic, with no atmosphere, blur or lighting. Photos have lens blur, which raises measured fill and lowers gaps. Part of the density gap may therefore be a measurement mismatch rather than a modelling error.
- **Cost not comparable.** Grow time per 80-year tree was 0.9 to 1.3 s on a heavily loaded machine (load average 18 to 45 from other work). S5 measured 0.39 s on a quiet machine. Rerun on a quiet machine before quoting.

## Next

1. Blur renders by the photos' effective point spread function, to measure how much of the gap is measurement mismatch.
2. Keep foliage further inward along each limb. Two options: a lower shed threshold for needle-bearing order-2+ twigs, or a shade-tolerant light response (AF is very shade tolerant, per Silvics). Target: gap_mid at or below 0.45.
3. Grow the clean reference set to at least 12 photos per species.
4. Find published targets for dead-branch persistence, whorl-spacing CV and fork frequency, then score e03, e05 and e06 again.
