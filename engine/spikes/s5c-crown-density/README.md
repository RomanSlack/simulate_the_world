# Spike S5c: conifer crown density

Task: [tasks/spikes/s5c-conifer-crown-density.md](../../tasks/spikes/s5c-conifer-crown-density.md). Follows [S5b](../s5b-conifer-realism/README.md). Owner: claude-agent-s5c, 2026-12-10/11.

**Result.** The side-view gap fraction inside the crown outline fell from 0.63 / 0.63 / 0.60 (lower / middle / upper third) to 0.29 / 0.40 / 0.50. Photos give a median of 0.28 / 0.35 / 0.40 on the tune set and 0.22 / 0.35 / 0.42 held out. The realism score on the **6 held-out photos** rose from 65.7 to 75.9 (+10.2). On the 8 tune photos it rose from 68.6 to 76.3. A disjoint seed set reproduces each kept step (below).

Three changes were kept. Two of them change growth (`shade`, `fol`) and one is render only (`star`, with Abies STAR on every shoot). Final configuration: `ret,shade,star,fol`. `SIM_VERSION` is `trees-conifer/growth@s5c.0`. Tree 0 hash is `ae20e45e80772085`. With all switches off, the tree reproduces S5 bit for bit (hash `b509713f`).

## Run

```sh
./run.sh                                   # builds to /data/stw/cargo-target/s5c
B=/data/stw/cargo-target/s5c/release/s5c-crown-density
$B measure ret,shade,star,fol s5c-final    # 4 trees x 80 years, about 1 min on 32 threads
python score.py refs                       # segment the reference photos (once)
python score.py score s5c-final            # score on tune and holdout
S5B_SEEDS=2 ...                            # disjoint seed set (addresses 21 to 24) for noise checks
S5C_SET=shade_k_pm=250,... $B measure ...  # exploration-only parameter overrides
CARGO_TARGET_DIR=/data/stw/cargo-target/s5c cargo test --release   # replay on 1/2/7/16 threads
python sheet.py out.jpg tagA:label tagB:label [--crop]; python chart.py out.png s5c-final
```

## What was wrong: S5b's explanation was refuted

S5b blamed branch shedding: the light model sheds interior foliage once newer growth shades it. Two checks show that is not the cause.

- **Shedding is not it.** With shedding switched off entirely (`shed_pm=0`), the gaps stay at 0.59 to 0.61. Lowering shoot minima, raising dormancy, raising bud-break rates and raising whorl caps also leave the gaps between 0.57 and 0.64.
- **Shaded buds are the problem.** The new diagnostics (`diag` in arch.json) put the median bud light at about 25% of full light, with p10 at 13%. Through Borchert-Honda allocation those buds get almost no vigour. Interior buds stay alive but flush shoots shorter than the minimum, so foliage only grows on the outer 30 to 50 cm of each limb. The foliage length by relative radius, in quarters from trunk to tip, was 3 / 14 / 51 / 32%.
- **Real fir and spruce behave differently.**
  - Schoonmaker, Lieffers and Landhäusser 2014 (PLoS ONE 9:e104187): white spruce lower branches at 2.9% light keep 100% bud flush, with shoots only about 2 cm shorter.
  - Claveau et al. 2002 (Can J For Res 32:458): subalpine fir height growth increases with light only above about 25% light.
  - Survival minima are about 1% of full sun for AF (Klinka et al. 1992, secondary snippet) and 2.5% for balsam fir. S5b's 1.5% shed threshold is therefore reasonable. The growth response below about 25% light is what was wrong.

## Sources used for the changes

| Quantity | Value | Source |
|---|---|---|
| Shoot silhouette to total area ratio, STAR | Abies 0.28, Pinus 0.16 | Stenberg 1996, via Messier et al. 1999 |
| STAR | 0.1 to 0.3 for Engelmann spruce (ES) and subalpine fir (AF) shoots, lower in sun shoots | Carter and Smith 1985 (abstract only) |
| Shade-shoot STAR | about 40% higher than sun shoots | Thérézien et al. 2007 |
| Needle longevity, mature trees | AF 10.1 ± 5.0 yr; ES 7.2 ± 2.5 yr | Berner and Law 2016, Sci Data 3:160002 |
| Needle longevity | AF 8.0; ES 7.5 | Reich et al. 1998 |
| Needle longevity, saplings | AF 6.6; ES 6.8 | Claveau et al. 2002 |
| Leaf area to sapwood area, LA:SA | ES 0.30 to 0.36 m²/cm² | Kaufmann and Troendle 1981; Waring et al. 1982; via McDowell, White and Pockman 2008, Ecohydrology 1:193 |
| FIA crown density, AF | 49.3% (n = 1157) | Randolph and Thompson 2010, GTR SRS-127 |
| FIA foliage transparency, AF | 11.7% | same |
| FIA crown density, ES | 45.2% | same |
| FIA foliage transparency, ES | 11.8% | same |
| Shade shedding | fir sheds lower branches more readily than spruce | Messier et al. 1999 |

On measured crown gap fraction or LAI for Wasatch stands: no stand-level side-view gap fraction was found. FIA crown density is the nearest field measure. It is the share of the crown outline blocked by foliage, branches and fruit, and its definition differs from the side-view mask used here. Read naively it implies a gap of about 0.5, which is more open than the photo medians (0.22 to 0.42). The score therefore stays anchored on photos, and FIA is only a plausibility bound. Open-grown trees in photos are denser than the average FIA tree (stand trees are included), so the bound is consistent.

## The climb (all in `experiments.jsonl`, 24 lines)

Scores are given as tune / held-out. Δ is measured against the baseline of that step. The success criterion is held-out. "Kept" also required tune to rise (the S5b rule) and a seed-set-2 check that reproduced the gain.

| Tag | Change | Tune | Held-out | Gaps L / M / U | Verdict |
|---|---|---|---|---|---|
| e00 | S5 baseline | 66.3 | 67.1 | 0.60 / 0.62 / 0.60 | reference |
| e01 | S5b final (`ret`, 14-yr needles) | 68.6 | 65.7 | 0.63 / 0.63 / 0.60 | start |
| e02 | `fol` alone: foliage light counts in the branch balance | 63.8 | 61.8 | 0.63 / 0.60 / 0.58 | reverted |
| e03 | `shade`: saturating bud light response, K = 10% | 70.5 | 65.9 | 0.45 / 0.51 / 0.54 | **kept**; seed 2: +3.5 / +0.4 |
| e04 | `star` alone | 65.6 | 68.9 | 0.55 / 0.59 / 0.63 | reverted |
| e05 | shade + `star` (sun 0.16, shade 0.28) | 71.3 | 67.9 | 0.37 / 0.47 / 0.58 | **kept**; seed 2: +1.4 / +2.6 |
| e06 | shade + `pipe` (LA:SA sapwood) | 70.9 | 66.2 | 0.46 / 0.52 / 0.54 | reverted (noise) |
| e07 | shade with K = 25% | 67.4 | 66.1 | 0.50 / 0.55 / 0.57 | reverted |
| e08 | shade + 10-yr needles | 70.2 | 65.3 | 0.42 / 0.52 / 0.54 | reverted (noise) |
| e09 to e12 | shade + star + pipe / dead / reit / crown | 71.9 to 72.7 | 68.0 to 68.7 | about 0.36 / 0.46 / 0.58 | reverted (noise or smaller) |
| e13 | shade + star + `fol` | 74.5 | 73.3 | 0.29 / 0.42 / 0.57 | **kept**; seed 2: +2.2 / +4.8 |
| e14 to e17 | + pipe / crown / dead / reit | 74.0 to 74.8 | 72.9 to 75.4 | about 0.29 / 0.41 / 0.57 | reverted |
| e18 | sun-shoot STAR 0.16 to 0.28 (Abies value) | 76.3 | 75.9 | 0.29 / 0.40 / 0.50 | **kept**; seed 2: +2.2 / +3.1 |

Notes:

- **`fol` alone loses, but wins after `shade`.** The branches it keeps alive still carry starved buds, so the gaps do not change and the extra tips inflate DBH. Once `shade` lets those buds flush, the retained twigs fill the interior.
- **Interactions limit the one-change-at-a-time rule.** `e15-crown` had the best held-out result of its round (75.4) but lost on tune, so it was reverted by the rule.
- **Held-out noise.** Seed-set-2 deltas on held-out ranged from +0.4 to +4.8 for changes whose tune gain reproduced. Treat single-run held-out differences under about 2 points as noise.

## Reference set: 6 to 14 photos, 6 held out

- **Screening.** I screened 744 Commons candidates from the Abies lasiocarpa and Picea engelmannii categories plus a full-text search. I downloaded 19 and annotated 4 as usable:
  - pien-12: a 1959 USFS print of a lone open-grown Engelmann spruce, public domain, whole crown clean.
  - abla-14, abla-17, abla-20: upper crown clean.
- **Rejections.** Clean whole-tree-on-sky photos of these species are rare. Most candidates show merged groves, crowns cut by the frame, or a forest background. Every rejection has a reason in `references-manifest.json`.
- **`clean_rel` (new).** Each photo now records the range of relative heights where the crown is seen against clean sky. Height-bin metrics (gap and width profiles, gap thirds) are scored only inside that range. Whole-tree metrics (crown W/H, centroid, fill, boundary dimension, spectrum) use only fully clean photos. This re-admits 4 of S5b's exclusions (abla-02, pien-02, pien-03, pien-04) for their upper crowns.
- **Split.** The split rule was fixed before any scoring: S5b's splits are kept, and photos added in S5c alternate holdout / tune in file-name order. The result is 8 tune and 6 held out.
- **Coverage per held-out metric.** Gap metrics use 4 to 6 held-out photos. Whole-tree metrics use 2 held-out photos (abla-03, abla-09), because none of the new held-out photos is fully clean.
- **Storage.** Photos live under `$STW_DATA/bench/refs/heldout/trees-conifer/`. They are never in git or the gallery. Stats are in `refstats-s5c.json`, so S5b's `refstats.json` is untouched.

## Determinism

- **Discrete decisions** use integer hashing only.
- **The new light terms.**
  - `shade` computes `L(full+K)/(L+K)` in integer arithmetic.
  - `fol` sums foliage light basipetally in integers, from a `par_iter` collected in order.
- **Replay test.** `s5b_s5c_features_replay_bit_exact_across_thread_counts` grows a 13-year stand with every growth switch on (`dead,reit,weather,damage,ret,crown,fol,shade,pipe`) on 1, 2, 7 and 16 threads and gets identical hashes. All 4 tests pass.
- **Clippy.** `cargo clippy -- -D warnings` fails on one `collapsible_if` in the leader-damage code inherited unchanged from S5b. It is not touched here.

## What is still wrong (next steps)

1. **Height/FVS is 0.62, below the 0.75 floor (A drops 100 to 94.6).** DBH comes from the pipe model summed over tips, so denser foliage inflates DBH (25.7 to 44 cm at 12.3 m). Two routes:
   - Sapwood from foliage at the measured LA:SA (`pipe`): DBH 34 cm, ratio 0.68. It was reverted because the score cannot see the difference, but it is the better-sourced model.
   - Fixing the 12.3 m height at 80 years, which is also low against FVS.

   Recommend `pipe` plus a height-growth check as the next task, scored by A on its own.
2. **Upper-crown gap is 0.50 vs 0.40, and the boundary dimension is 1.56 vs 1.65.** The top third is still too sparse and its outline too smooth. Candidates:
   - Leader and upper-whorl shoot counts.
   - Second-order density in sun.
   - The render's 2 px coverage threshold on thin sun shoots.

   A blur test shows how strongly measurement affects these numbers. A 1 px photo-like blur at 512 px moves the render gaps by -0.04 to -0.05, so camera optics matter at this level.
3. **Needle retention.** 14 years is at the top of the measured AF spread (10.1 ± 5.0). Ten years scored the same within noise; prefer 10 when the score can tell.
4. **The shade constant K = 10% of full light is judgment.** No measured half-saturation of shoot growth against light was found for adult crowns. K = 25% (from sapling height growth) scored worse.
5. **The reference set is still small** (2 fully clean held-out photos). The next gain in rigour is field photos taken for this purpose (open-grown trees against sky, Wasatch), not more Commons searching.
