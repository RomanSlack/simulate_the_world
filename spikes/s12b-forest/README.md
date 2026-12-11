# Spike S12b: forest renderer cost, stand-level coverage, pop-free fades

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s12b-forest-cost-and-stand-volume.md](../../tasks/spikes/s12b-forest-cost-and-stand-volume.md). Starting point: [S12](../s12-forest/README.md). This directory began as a copy of `spikes/s12-forest` at commit 11c7971, so S12 stays reproducible as it was. Every attempt, kept or reverted, is one line in [experiments.jsonl](experiments.jsonl) (b00 to b11).

**Answer (short):** Not yet. Per-pixel lighting cones were 58 to 89% of every band (b00), so this spike moved lighting into a per-variant light atlas, made the ground sky a stand mean, fitted the far volume to stand coverage, and used S12's stand material F alone from 1 km. On the L40S, p99 per band drops 1.4 to 3.9x between 1 km and 3 m. It drops about 1,000x at 4 km (F only, 0.06 ms). The 0.3 m band gets 1.2x slower. Two bands pass 1 ms (16 km and 4 km). Five bands are still 25 to 99 ms. The worst mean luminance error per sun falls from 16 to 25% to 8 to 14%, but only 7 of 21 (distance, sun) cases are within 3%: the same count as S12, in different places. Alpha fades cut resolved-frame pop 4x on average but leave p99 at 4.2e-2 against a 1e-4 gate. What remains is structural: the cost is now the primary volume march and BVH traversal, not lighting (Paths to 1 ms).

All GPU numbers below are from the rented **NVIDIA L40S** pod (`tools/remote`), not the reference RTX 4070 SUPER. The owner's machine was overloaded and the lead moved GPU work to the pod. Reference-machine timing is still to do; the early local profiles (b00 to b05, reference machine) are in experiments.jsonl.

## Rerun

```sh
# from the worktree root; the pod regrows nothing: push the exact S12 library once (1.3 GB)
cp -L /data/stw/spikes/s12b/{kfit-v3,sfit-v3,ftab-v5,kstand-v1}.bin /data/stw/spikes/s12b-l40s/
rsync -azL -e "ssh -F /data/stw/runpod/ssh_config" /data/stw/spikes/s12/library-v4.bin stw-pod:/workspace/stw/spikes/s12lib/
STW_PUSH_DATA=spikes/s12b-l40s tools/remote spikes/s12b-forest/pod_run.sh setup
P="STW_PULL_DATA=spikes/s12b-l40s"
env $P tools/remote spikes/s12b-forest/pod_run.sh bake          # eng2 calibration bake (ftab-b3), 8 short holds
for s in ladder-near ladder-far ladder-ff ladder-kst pop1 pop8 bench-quick bench-full prof-split prof; do
  env $P tools/remote spikes/s12b-forest/pod_run.sh $s
done
# analysis (local, light): link pulled images next to the S12 references, then tables and charts
cd /data/stw/spikes/s12b-l40s/img && for f in *; do [ -e ../../s12b/img/$f ] || ln $f ../../s12b/img/$f; done
cd -; cd spikes/s12b-forest
python3 table.py f8 /data/stw/spikes/s12b/results-f8.jsonl
S12B_DIR=spikes/s12b-l40s STW_CLK_MIN=2268 STW_PSTATE_UTC=1 python3 report.py bench s12q s12bq s12bqf s12b-full
```

Final engine options: `--latlas --gsky --gcone` with `kstand-v1.bin` present and `S12B_FTAB=ftab-b3.bin`, plus `--fstart 500 --fwidth 500` for F from 1 km. The kstand fit was made with `s12b-forest kstand`, and the bake with `pod_run.sh bake`.

## What was built (on top of S12)

All of it lives in one compute shader ([src/forest.wgsl](src/forest.wgsl)), like S12. New paths are opt-in flags, so the S12 path (`eng_main`) still runs unchanged for A/B.

- **`prof` command** (b00): median GPU time of N timed frames per distance, with one pass disabled per config (diagnostic flags: no sun cone, no sky cones, no volume march, no primary geometry, no contact ray). Output goes to `prof.jsonl` in the data dir. Env: `S12_PROF_N`, `S12_PROF_D`, `S12_PROF_CFG`.
- **Light atlas** (`--latlas`, b01 and b06):
  - `light_main` bakes stand-context sun transmittance and sky visibility for every voxel of every variant's volume at mips 1 to 5. It uses the same cone traces S12 ran per pixel, averaged over placements of that variant inside the hashed stand.
  - Storage: Rg16Float (sky, mean sun) plus two Rgba16Float textures holding sun transmittance for 8 local sun azimuths.
  - Own-tree self-shadowing depends on where the sun sits relative to the tree's random rotation. The first version (b01) averaged over rotations and lost the sun and shade sides of each crown, so b06 added the azimuth bins.
  - It stores visibility only; radiance stays runtime (ADR 0010 rule 4). It is re-baked when the sun moves: 0.45 s on the L40S for 9 variants. An engine would update it incrementally.
- **`eng2_main`** (flag 2048, selected with `--latlas`):
  - Each volume sample is lit from the atlas, with no opacity bins and no per-pixel cones.
  - Geometry hits are lit from their own tree's atlas after the contact ray.
  - Up to 3 geometry layers are composited in depth order with the volume march, so fading needles can be partly transparent.
  - The ground keeps its per-pixel sun cone (sunlit visible ground, the J term).
- **Ground sky as a stand mean** (`--gsky`, b04): `gsky_main` averages sky visibility over 4,096 hashed ground points once per bake, and ground pixels read that instead of tracing 4 sky cones.
- **Near geometry with per-pixel cones** (`--gcone`, b08): geometry hits nearer than 10 m trace their own cones. The atlas holds a variant's mean stand context, while near views fill the screen with one or two trees whose real context differs from the mean by up to 2.3x in sun and 1.5x in sky. b08 measured this: at 0.3 m the atlas was +70% and per-pixel cones +3%.
- **Stand coverage fit, kstand** (b03): one sigma scale per (mip, view-zenith bin), fitted by bisection so an orthographic tile of V trees covers what the same tile of G0 needles covers. Stored in `kstand-v1.bin`, applied in `tree_sigma` (camera and shadow rays). `S12_NOKST=1` disables it. Mip 5 needed 0.73 to 1.87 (the coarse volume was too open off-nadir), mips 0 to 3 0.83 to 1.04.
- **eng2 calibration bake** (`S12B_FTAB=ftab-b3.bin`): S12's F table and per-mip V calibration, re-baked with the V tiles rendered on eng2 (the light atlas is re-baked per bake sun direction). G0 tiles stay on the S12 path with per-pixel cones. A first bake (b2) also lit G0 by the atlas and pushed the atlas's low-sun bias into F (-13 to -16% at 16 km); that was found and fixed in b10.
- **Empty-space skipping** (`--skip`, b05): a coarse-mip probe per empty sample per candidate tree, jumping to the exit of an empty 0.8 m voxel. Not kept.
- **Per-element fades** (`--fade w`, `--awiden`, b07): elements crossing a hash-thinning threshold fade over a hash window of width w instead of switching. With `--awiden`, survivors keep their coarse width and carry the removed area as opacity (true alpha) instead of being widened geometrically.
- **Pop with resolved frames** (`pop --pspp K`): each frame of the approach is the average of K jittered sub-frames, the image a TAA-resolved engine shows.
- **Pod plumbing**: [pod_run.sh](pod_run.sh) stages. `S12B_DIR` selects the data dir, `NOREF=1` lets `ladder.sh` render without local references, `STW_CLK_MIN` sets the full-clock threshold (90% of max on the pod: 2,268 of 2,520 MHz), and `STW_PSTATE_UTC=1` reads the pod's UTC nvidia-smi logs.

## Results

### Cost per band (forest pass, 1920x1080, L40S)

Approach path 16 km to 0.3 m (S12's bench). p99 ms per band. S12 and S12b were benched in one exclusive hold on the same pod (quick mode, 140 frames). The final config also ran the full 1,400-frame bench: 1,314 frames at full clock, median 2,460 MHz, load 11 to 12 (other agents' CPU work; GPU exclusive).

| Band | 16 km | 4 km | 1 km | 200 m | 30 m | 3 m | 0.3 m |
|---|---|---|---|---|---|---|---|
| S12 (code at a79aa34 = s12-v7b), all frames | 0.09 | 62.8 | 97.8 | 170.6 | 191.4 | 71.2 | 34.8 |
| S12b, F from 2.5 km (quick) | 0.06 | 12.9 | 35.0 | 85.9 | 98.4 | 52.1 | 40.9 |
| **S12b final, F from 1 km** (full bench, full-clock frames) | **0.06** | **0.06** | **24.9** | **85.0** | **98.9** | **52.5** | **41.6** |
| p50 of the final | 0.06 | 0.06 | 6.4 | 55.8 | 85.5 | 50.2 | 36.4 |
| gain p99, S12 / final | 1.5x | 1,000x | 3.9x | 2.0x | 1.9x | 1.4x | 0.84x |

S12 ran at lower clocks on the pod: only 92 of 140 frames at full clock (median 2,355 MHz), because its long frames hit the L40S power limit. So its row uses all frames. Its full-clock-only p99 is 0.09, 62.8, 97.8, 118.6 (11 frames), 117.8 (1 frame), 71.7, 34.8. For reference, S12 on the RTX 4070 SUPER measured 0.17, 139, 206, 353, 407, 144, 104 ms. The L40S is about 2x faster on this code.

**Where the final config spends its time** (`prof`, median of 6 frames at the ladder distance, one pass off per column; exclusive pod lock, 96 to 100% of samples at full clock):

| ms at | all | no volume march | no cones | no primary geometry | volume share |
|---|---|---|---|---|---|
| 1 km | 7.1 | 2.8 | 5.8 | 6.1 | 61% |
| 200 m | 52.8 | 14.8 | 45.2 | 47.7 | 72% |
| 30 m | 91.8 | 28.2 | 80.8 | 87.7 | 69% |
| 3 m | 51.6 | 47.8 | 28.2 | 32.4 | 7% (cones 45%) |
| 0.3 m | 36.4 | 34.5 | 18.7 | 25.5 | 5% (cones 49%) |

**One change at a time** (same hold, ms at the ladder distance):

| ms | 4 km | 1 km | 200 m | 30 m | 3 m | 0.3 m |
|---|---|---|---|---|---|---|
| S12 path in this binary (kstand, b3 bake) | 31.7 | 91.2 | 127.0 | 180.5 | 50.9 | 34.0 |
| eng2 + light atlas + ground sky mean + gcone | 5.1 | 24.3 | 51.8 | 89.9 | 51.0 | 35.9 |
| same without gcone | 5.1 | 24.2 | 52.0 | 90.5 | 33.3 | 20.5 |
| same with skip (b05) | 6.5 | 30.4 | 65.9 | 98.9 | 50.6 | 35.6 |
| same with alpha fades (b07) | 5.1 | 24.6 | 52.4 | 113.7 | 125.1 | 75.9 |
| final: F from 1 km | 0.06 | 7.0 | 52.0 | 90.3 | 50.9 | 35.9 |

Removing per-pixel cones from the volume (light atlas) and the ground (stand sky mean) is worth 2.0 to 6.2x from 30 m to 4 km. Near, the S12 path and eng2 cost the same, because the cones come back with `--gcone` for accuracy. `--skip` was slower at every band (reverted). Alpha fades cost 2.1 to 2.5x near, because up to 3 geometry layers are traced per pixel.

### Mean luminance error vs brute force (camera, 960x540, 64 frames, S12 references)

| Sun | 16 km | 4 km | 1 km | 200 m | 30 m | 3 m | 0.3 m |
|---|---|---|---|---|---|---|---|
| side60, S12 | +2.3% | +13.8% | +24.7% | -3.7% | +4.6% | -1.5% | +3.4% |
| side60, S12b | +4.3% | +3.6% | **+0.8%** | -7.6% | **-0.6%** | **0.0%** | +3.8% |
| side60, S12b F from 1 km | | +3.0% | **+0.5%** | | | | |
| low20, S12 | -4.0% | +0.9% | +18.0% | +6.6% | +8.2% | +3.8% | -7.2% |
| low20, S12b | -4.1% | **-2.1%** | +10.9% | -7.5% | -13.8% | +3.5% | -5.2% |
| low20, S12b F from 1 km | | -4.7% | -5.1% | | | | |
| hot40, S12 | -1.1% | +5.3% | +15.7% | +2.5% | +8.6% | +2.5% | -2.5% |
| hot40, S12b | **-2.5%** | -3.9% | -8.8% | -9.9% | -6.4% | **+0.3%** | **-2.8%** |
| hot40, S12b F from 1 km | | -3.3% | -5.4% | | | | |

Bold: within the 3% gate. Charts: `397-s12b-luminance-error.png`; ladders `395` (side60) and `396` (low20).

- **1 to 4 km is fixed for brightness.** kstand alone takes side60 from +21% to +0.8% at 1 km and from +9% to +3.6% at 4 km (b03b). Stand coverage C rises from 0.80 to 0.85 (reference 0.89), and the sunlit-gap excess J halves. F alone at 1 km is within 5.4% for all suns at 1/1,000 of the cost. Block contrast is the cost: 0.66 to 0.85 at 1 km against the 0.9 to 1.1 gate, because F has no per-tree texture.
- **30 to 200 m regressed for low and back sun** (-6 to -14%). The error grows toward the top of the 30 m frame (-32% at the horizon row band, 0% at the bottom, low20), which is the volume. The light atlas is darker than per-pixel cones for low suns, and the V calibration absorbs only part of it.
- **3 m and 0.3 m are S12-quality** (within 5.2%) because geometry nearer than 10 m uses per-pixel cones again (b08).

### Popping (S7 definition, frames 340 to 575 = 100 m to 3 m, 960x540)

| Config | 1 spp p99 | 1 spp mean | 8 spp (resolved) p99 | 8 spp mean |
|---|---|---|---|---|
| abrupt (S12 rule) | 2.0e-2 | 8.9e-3 | 7.3e-2 | 2.9e-2 |
| fades, geometric widening | 4.9e-2 | 1.9e-2 | | |
| fades, alpha widening | 7.3e-2 | 2.2e-2 | **4.2e-2** | **6.8e-3** |

The gate is 1e-4. Mean pop on resolved frames, abrupt vs alpha fades, by band: 30 to 100 m 1.0e-2 vs 6.2e-4 (16x), 10 to 30 m 3.5e-2 vs 4.5e-3 (8x), 3 to 10 m 4.1e-2 vs 1.5e-2 (2.7x).

- At 1 spp, fades make pop worse. A pixel that samples one point of a sub-pixel needle shows its partial opacity as noise, and that noise changes with the threshold.
- On resolved frames, alpha fades work, and they work best where elements are smallest.
- The 1 spp abrupt number is lower than the resolved one because one centred sample misses most sub-pixel elements, whose disappearance then never shows up.
- The S7 gate for sub-pixel aggregates should be measured on resolved (TAA) frames; on 1 spp frames it measures aliasing.
- 3 to 10 m is still 150x over the gate. The likely cause is element size: needles there are several pixels, so a 0.5 hash window of fading is a visible change in a few frames. Wider windows near, or a distance-scaled window, are untested.

## Paths to 1 ms per band (what the profile says)

The remaining gap is 25x at 1 km, 85x at 200 m, 99x at 30 m, 52x at 3 m and 42x at 0.3 m (L40S). No lighting trick closes that: the volume march (200 m to 1 km) and the primary ray traversal (everywhere) have to change form.

1. **Beyond about 500 m: no per-tree work.** F (the stand material) costs 0.06 ms and is within 5.4% at 1 and 4 km. What it lacks is per-tree texture: block contrast is 0.66 to 0.85 against the 0.9 to 1.1 gate. The next step is a stand **height-field shell**: one ray-heightfield intersection per pixel against a canopy-top map built from instance positions, shaded with F's BRF plus a per-crown contrast term. That keeps per-tree texture at the cost of a terrain-like pass (expected about 0.5 ms; not built). It also replaces the 500 m to 1 km linear cross-fade with a hashed per-tree handoff.
2. **50 to 500 m: rasterize, don't march.** The volume march is 69 to 72% of the 30 m and 200 m bands at 52 to 92 ms. Trees there are 10 to 200 px tall. The candidates are, in order:
   - one impostor-like card per tree, rasterized, carrying an octahedral depth and normal plus the light atlas lookup (S1b showed compute raster at about 1 ms for millions of small primitives);
   - a capped march: at most 8 samples per tree box, using the coarse mip directly;
   - hardware ray tracing of the per-tree volume boxes, with a short march inside only.
   The light atlas carries over to any of these: lighting is already a texture lookup.
3. **0.3 to 50 m: geometry by raster or hardware RT, lighting by atlas plus a neighbour term.** G levels are millions of needle strips. S12's software BVH is about 30 to 50 ms here even without cones. A visibility buffer (compute raster, S1b and S13b) or hardware RT through a native API would be 10 to 50x cheaper on primary visibility. The near accuracy fix (`--gcone`) costs 45 to 49% of these bands. The cheaper version is to bake only own-tree self-shadowing into the atlas and get neighbour shading per instance from a few coarse-mip cones per tree (not per pixel), stored in an instance buffer.
4. **Pop on resolved frames** is 4.2e-2 p99 with alpha fades. Next to try: a fade window that widens with element size on screen, and measuring under TAA as the engine will run. Fades only make sense with true alpha, and they cost 2x near while primary visibility is a BVH trace. With a raster visibility buffer, alpha-to-coverage plus TAA makes them nearly free.

## What the lead must decide

1. **Adopt "visibility baked, radiance runtime" lighting for forests (light atlas), or not.** It removed cones as the dominant cost (2 to 6x, 30 m to 4 km). It is a bake of sun visibility per sun direction: allowed by ADR 0010 rule 4 as I read it (no radiance, sky or time of day stored), but it is sun-direction dependent and needs an update policy (0.45 s per full rebake here). Known error: -6 to -14% at 30 to 200 m for low and back sun. It needs a ruling on whether a per-sun-direction visibility cache counts as "baked lighting".
2. **Switch to the stand material F at about 1 km instead of 2.5 to 4 km.** This takes 4 km to 0.06 ms and 1 km to 7 ms, with mean error within 5.4% for all suns, at the cost of per-tree texture (block contrast 0.66 to 0.85). Recommendation: yes, and fund the height-field shell (path 1) to win back contrast.
3. **Redefine the S7 pop gate for sub-pixel aggregates on resolved (TAA) frames.** At 1 spp it measures aliasing: fades double it there and cut it 4x on resolved frames. This touches ADR 0010's verification section, so it needs an ADR amendment.
4. **Fund the renderer change, not more S12 tuning.** No band from 1 km to 0.3 m is within 25x of 1 ms after this spike, and the profile says why (volume march and BVH traversal). The next spike should be raster or hardware RT for G levels plus a capped or rasterized mid-range representation (paths 2 and 3), measured on the reference GPU.
5. **Accept the per-tree budget in the task (1.0 ms per band) as the target**, or set the forest share of the 10 ms frame explicitly. With the paths above, the realistic next milestone is about 5 to 10 ms per band.

## Limits

- All numbers are on the L40S, not the reference GPU, and cost scales differently there (S12 was 2x faster). The reference-machine bench is still to do.
- Camera observer only, 3 suns, one stand (S12's 9 S5c firs, 2.5 m cells). The eye observer, other densities and slopes were not rerun.
- The light atlas is per variant and per sun direction. A real engine needs it per species and variant, plus an update scheme when the sun moves (0.45 s per full rebake here).
- The regrown tree library on the pod differed bitwise from the cached `library-v4.bin`, which had been grown from an older `library-v3.bin`. All runs here used the cached file (pushed, sha256 62b4a6b9...). S12's rerun instructions would therefore produce a different library than the one its numbers used.
- F's 500 m to 1 km blend is still a linear cross-fade of two full representations, the ADR 0010 rule 5 violation S12 noted.
