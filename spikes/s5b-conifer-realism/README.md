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

Switches (`Cfg` in `src/lib.rs`): `needles` (render-time needles, needle-model leaf area), `ret` (needle retention 14 years), `dead` (starved branches die in place and fall in pieces), `reit` (latent buds on old wood refoliate the interior where light allows), `weather` (stand-wide AR(1) growth factor per year), `damage` (leader loss, replacement by one or two laterals), `crown` (see results).
