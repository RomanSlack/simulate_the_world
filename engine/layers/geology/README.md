# Layer: Geology (`geology`)

**Maturity:** M1 (Specced), first slice (rock exposure) running behind `--rock`
**Bands:** B1-B5 (rock exposure: B2-B4 now; the close end through materials and terrain-micro)
**Depends on:** `terrain` (height pages, albedo pages), `procgen-core` (planet-fixed noise), data: HLS June NDVI, USGS geologic map of Utah
**Depended on by:** app resolve (rock albedo), `trees-conifer` (stands avoid rock), `materials` (rock material), later `soil`, `terrain-micro`

## Purpose

What the ground is made of where it is not covered: rock types, outcrops, their colour and structure. First slice (geology-0001): **where bare rock is exposed**, as one planet-fixed field every layer reads, so the face of Mount Olympus is pale quartzite from 25 km down to a stand on the face. Not this layer: the rock material's appearance function (`materials`, ADR 0018), grain-scale geometry (`terrain-micro`), soil (`soil`).

## What reality looks like

- Mount Olympus (Wasatch front, 2,751 m): the west face is Tintic Quartzite and the Precambrian Big Cottonwood/Mutual quartzites and shales (USGS SGMC Utah: units `CA1;5` Tintic Quartzite, arenite; `pCAs;5`), steep (lidar 1.2 m slopes: face cells mean 40 to 52 deg), pale grey-tan weathered quartzite on ribs and slabs, conifers and maple in the gullies and on benches (photo vv014).
- June NDVI (HLS v2.0, 30 m) on the face: 0.45 to 0.55 (bare fraction 0.4 to 0.5 against end members 0.04 bare, 0.85 dense canopy); the lower slopes 0.65 to 0.77.
- Rock albedo (linear, 630/550/445 nm) from unmixing terrain's 30 m June albedo against the rock fraction over the unit's cells: quartzite-sandstone 0.21/0.17/0.11 before topographic correction (index.json `end_members`; the fit with the topographic factor is in the same file).
- Measured bias: terrain's albedo pages are not topographically corrected; quartzite cells with f > 0.5 read red 0.11 at cos i 0.3 to 0.5 and 0.18 at cos i > 0.85 (HLS overpass about 10:45 local, sun 63 deg at azimuth 118 deg). The west face reads about 1.5x too dark.

## Representation per scale band

| Band | Representation | Source | Handoff |
|---|---|---|---|
| far (5 to 25 km) | the cell fraction f (level 18, 38 m; area means to level 12), footprint mean of the placement = f | data | cell fraction stays the mean of every finer view (rule 4) |
| mid (100 m to 2 km) | rock placed inside each cell: steep lidar slopes first (z score against the cell's 1.2 m slope stats) plus planet-fixed fbm (0.5 to 32 m), footprint-prefiltered | data + procedural | per-pixel cover e, mean f |
| close (1 cm to 10 m) | rock material (bedding, joints, lichen) in `materials`, relief in `terrain-micro` | procedural (next steps) | e selects the material |

## Inputs

- `vis.depth` (render-core).
- Rock field pages `$STW_DATA/derived/geology/rock/v2` (`$STW_GEOLOGY_ROCK` overrides), built by `tools/build_rock.py` on the pod from HLS June composite (terrain-0017), terrain height pages (v4 lidar via `$STW_TERRAIN_PAGES`), the USGS SGMC Utah shapefile (`raw/geology/UT.zip`) and terrain's June albedo level 18.

## Outputs (contract)

ADR 0025 (Proposed): `geology.rock` (Rgba8Unorm, pixel grid): x rock cover e (footprint mean), y cell fraction f, z (lithology id | topographic albedo code << 4) / 255, w 1 where the field has data. `Geology::end_members`: per-lithology rock albedo (linear rgb). The unmixing rule and the stand weight are in the ADR. `geology.rock_albedo` and `geology.rock_normal` (Rgba16Float, pass `geology.rock_material`): the quartzite material's albedo ratio (area mean 1, w 1 where evaluated) and shading normal on rock pixels (ADR 0025 decision 5).

## Budgets

- GPU (L40S, p50, shared lock, not timing runs, 2026-12-12): `geology.rock` 0.068 ms and `geology.rock_material` 0.123 ms at vv014 (1920 x 1285); 0.059 and 0.191 ms at the west-face stand (1920 x 1080). Lines on the 4070 SUPER (lead 2026-12-12; measured ratio to the L40S about 1.5): placement 0.15 ms (ADR 0025), rock material 0.20 ms (ADR 0017 amendment 1, proposed, until the page bake, materials-0008). vv014: about 0.10 and 0.18, inside. West-face stand: material about 0.29, over until the bake. Timing groups `geology` and `geology.material`.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450), `geology.rock` and `geology.rock_material`: vv014 0.10 / 0.10 and 0.18 / 0.18, olympus-air 0.15 / 0.15 and 0.22 / 0.23, Dive at 88 m 0.18 / 0.19 and 0.32 / 0.33, summit 0.21 / 0.22 and 0.06 / 0.06. The RTX 4070 SUPER has not been timed on this build.
- VRAM: field 15 MB (level 18 box, 1920 x 1920 cells x 4 B, plus coarser levels).
- Disk: 16 MB per field version.

## Metrics

| Metric | View | Target | Current |
|---|---|---|---|
| Rock-region CIELAB vs photo (rock 69.6/+0.6/+9.5 in the PNG scorer) | vv014 solved pose, v4 | dE < 5 in radiance at fixed exposure | see Log |
| rock / forest fraction vs photo (23.9% / 42.4%) | vv014 | within 25% | see Log |
| placement mean vs f, area weighted | `tools/cov_twin.py` on lidar slopes | within 0.02 | see Log |

## Open questions

1. Terrain should topographically correct its albedo pages (the factor k lives here until it does).
2. Rock end members from fresh-rock spectra (USGS splib quartzite) vs unmixing: unmixing keeps rule 4 against measured data; spectra would give lichen-free rock.
3. Snow (the couloir in vv014) is snow-ice's.

## Log

- 2026-12-11 (geology-0001, claude-agent-rock1): layer started. `tools/build_rock.py` (field from HLS NDVI, 1.2 m lidar slopes, SGMC Utah lithology, unmixed end members, topographic factor), `geology.rock` pass, resolve unmixing and stand interim behind `--rock`, ADR 0025 proposed. Numbers in `experiments.jsonl` and the journal.
- 2026-12-12 (claude-agent-rock1): field v2. f = min(NDVI bare fraction, the lidar cliff share), where the structure score is q = slope + 0.5 convexity over 47 +- 5 deg, following the lead's review of 1052. Each level-18 cell on lidar with 0 < f < 1 gets a 16 x 16 rock mask at 2.4 m: the round(256 f) highest-q sub-cells. 390,871 masks, 12.5 MB. The pass reads the mask with footprint box means, so the cell mean is f at every footprint. A screen-space score from depth was tried first and dropped: at 6 km the drawn mesh is flat at pixel scale, and every placement arm gave the same cover. The albedo is now terrain-0022's corrected v4-june, so k = 1. Quartzite A_r is 0.237/0.208/0.152: the chroma comes from USGS splib07 lab spectra, because the purest 30 m cliff cells are tan mixtures with cured grass (b/r 0.50). At vv014: screen cover 0.171 vs f 0.180; rock 22.4% (photo 23.9); cliff band 47.8% (59.4); lower band 9.5% (6.0); radiance b/r 0.705 (0.710). Gallery 1053 to 1055. The close west-face view fails: square cell edges, a saturated green rest, and no rock material.
- 2026-12-12 (claude-agent-rock1): masks continue across cells. Each lidar cell's threshold on its 16 x 16 q (between the n-th and n+1-th highest) is interpolated bilinearly between cell centres, every lidar cell gets a mask, and f becomes the mask mean (631,719 masks, 20 MB). Cells without a mask now read the bilinear f, so none shows as a square. Rest class 1 (stand on rock, bit 7 of z): bedrock with lidar and cliff share > 0.2, 57,689 cells. Their f is the rock share of the sunlit part from mixture analysis with a shade member (rock, conifer canopy A_c 0.043/0.065/0.026, shade). Red unmixing without shade gave 0.25 on the Olympus face because the overpass sees tree shadows on the rock gaps; with shade it gives 0.40. `rock_unmix` returns `stand_on_rock` and `gap` (A_r) for trees-conifer (contract agreed with forest1), and the class 1 rest is A_c. At vv014: cover 0.230 vs f 0.239, rock 22.4% (photo 23.9), cliff band 48.4/21.0 rock/green (photo 59.4/11.4), lower 9.4/38.8 (6.0/58.0). Gallery 1056, 1057. Open: the rest shows 30 m albedo texel steps when f is high (the residual amplifies them by 1/(1 - f), hypothesis), 2.4 m mask blocks show as soft squares at a few metres (for the material's joints and bedding), and crowns on rock wait on forest1.
- 2026-12-12 (claude-agent-rock1): the west-face steps are not 30 m albedo texels. The rest set to rho, the stand off, the per-pixel cap off and rest class 1 off all leave them, and they are about 20 px at about 150 m, the 2.4 m mask sub-cells. They are left for the quartzite material, as the lead asked. Kept: f is no longer capped by the pixel's albedo, and the rest is held within [0.5, 1.5] x rho per channel, which removes the saturated green ground rest; vv014 is unchanged. The bright green on the face is rest class 1 (conifer A_c) drawn flat until trees-conifer draws crowns on rock. Gallery 1058.
- 2026-12-12 (claude-agent-rock1): rock edges are contours, not 2.4 m blocks (lead's request after 1058). Each mask now stores q - t per sub-cell (4 bits, 2 deg codes, sign = rock) and a per-cell edge offset (83 MB). Near, the cover is the zero contour of the bilinear margin plus the offset plus planet-fixed value noise (5 deg, 1.2 m and 0.6 m octaves), antialiased over the footprint, continuing through cell borders. From two sub-cells it blends into box means of the margin signs, which are exact. The offset is solved per cell in the build so that the noisy contour covers n / 256: without it, isolated rock sub-cells shrink to half-area diamonds and sparse summit cells lost most of their rock. `tools/check_margins.py` (independent noise draw): mean error +0.0005, per-cell |error| 0.0027 (p95 0.0083), sparse cells 0.0192 vs 0.0196. Near pixels (< 1.5 km) take their cell key from the camera's f64 key plus the Jacobian, because the f32 ECEF sum quantised positions to about 0.5 m and drew edges as pixel blocks. vv014 rock 22.4% (unchanged), cover 0.237 vs f 0.239. Gallery 1059.
- 2026-12-12 (claude-agent-rock1): quartzite material and the class 1 shade split. The material is `quartzite_eval` in `layers/materials/shaders/include/quartzite.slang`. geology's new pass `geology.rock_material` evaluates it on quartzite rock pixels, and the resolve multiplies the rock's albedo by its ratio and shades with its normal. The terms: 12 m bed packages, 1.5 m beds with ledges and partings, joints every 2 and 3.5 m, major joints every 14 to 16 m, lichen (half the surface, from the splib07 halves of the end member) on a lattice stretched 4x down the vertical, varnish streaks, and micro-relief. Each term fades by footprint and is divided by its mean (the mask means are checked by the `quartzite_mask_means` test). Joints strike along the lidar cliff faces (axial mean downslope azimuth 17.9 deg); the bed dip (30 deg N) is provisional. At vv014 the rock mean is kept (L 67.8 vs 68.0 flat) and the rock high-pass texture is 0.151 vs 0.145 (photo 0.187). The photo's dark crack lines are not there yet: a 4 m blob octave matched the number but looked like camouflage. Cost: the geology group goes from 0.11 to 0.23 ms (vv014) and 0.39 ms (summit), L40S under a shared lock, not a timing run; over the 0.15 ms slice. Two L40S driver traps: computing octave seeds in the shader crashed pipeline creation, and stepped octave loops took 17 ms. Class 1 f now splits the shade member 0.75 to rock, calibrated to the photo's hand count: west face 0.415 to 0.498. vv014: rock 26.8% (photo 23.9), cliff band 55.7/16.9 (59.4/11.4), lower 12.1/35.1 (6.0/58.0). Gallery 1060 to 1062.
- 2026-12-12 (claude-agent-rock1): rock relief, part 1 of ADR 0027 (proposed): bed steps as normals. `qz_stairs` draws a staircase of treads on the bedding plane and joint-block risers (near vertical, turned +-25 deg per block). Risers take sin^2(slope) of the drawn plane, at two nested scales (12 m packages, 1.5 m beds), faded and antialiased by footprint. Without compensation the rock went 6% darker (L 63.6 vs 67.8), because the measured albedo is already the plane's. The albedo is therefore multiplied by light(plane) / area-mean light(staircase) at the current sun (rule 4), which gives L 67.6. vv014: p95/p5 26.8 (flat 25.3, photo 33.5), crop3 18.4 (16.7, 25.9), rock high-pass 0.174 (0.148, 0.187), rock 24.1% (23.9). The west face at 1 km now reads as blocks and ledges (gallery 1063). The class 1 shade split now applies only on the cliff band (ramp over cliff share 0.3 to 0.5): west face f 0.460, lower band 10.1% (photo 6.0). Part 2 (geometry through a terrain hook) waits on ADR 0027.
- 2026-12-12 (claude-agent-rock1): far structure at vv014 (lead on 1063). The 12 m packages drew diagonal stripes across whole faces at 6 km, where the photo shows near-vertical cracks and chutes. The package term now fades out from 1.5 to 2.5 km (`QzIn.pkg_on`) until the bed dip is measured. Open cracks now come from both joint sets: 16 and 14 m apart, 1 to 3 m wide, darkening 0.85, present along half their length. The hashes are salted with the planet-fixed 128 m block, because the phases repeat every 128 and 224 m. Each set shows only where its trace runs within about 40 deg of the local fall line. A alone drew shallow diagonals on the faces vv014 sees, and B alone was steeper but still too shallow. The far lichen's soft gain dropped from 1.5 to 0.6, which removes the camouflage blotches. vv014: p95/p5 25.6 (1063: 26.8, photo 33.5) and crop3 16.5 (18.4, 25.9). These numbers dropped because the stripes were adding the wrong contrast. Cost: geology p50 0.264 ms vv014, 0.299 ms west face (L40S, shared lock, not timing runs). ADR 0026 was renumbered to 0027. Its part 2 is reshaped by terrain's review: the hook covers only levels below the data level, replaces terrain's octaves on rock at the same per-octave RMS, picks octaves by level, and has an f64 CPU twin. Gallery 1064.
- 2026-12-12 (claude-agent-rock1): source of the vv014 blotches (lead on 1064).
  - Term switches (`STW_QZ_OFF`, QZ_OFF_* bits) and `--no-rock-material` leave the 50 to 100 m olive blotches and the diagonal banding unchanged. A temporary resolve edit drawing rock over every rock cell removes both.
  - They come from the class 1 rest composite: e x rock + (1 - e) x crown washes the stand's dark crowns into an olive tint. forest1 is changing it on trees-conifer 0024 (rock material as the ground, crowns over it with their coverage, cell mean kept; an amendment to ADR 0025 decision 4).
  - `tools/vv014_spectrum.py` (DoG bands of ln Y, a* and b* on the face box, 1 to 128 px, about 1 m/px) shows the excess is chroma, not luminance. a* at 1 to 2 px: 0.90 vs 0.44 in the photo. b* at 2 to 4 px: 2.01 vs 1.26.
  - Luminance has less power than the photo in every band. On the face, 1 to 2 px is 0.175 vs 0.247 and 64 to 128 px is 0.085 vs 0.154. On lit rock, 32 to 64 px is 0.091 vs 0.144.
  - The material now has open cracks shaded at the current sun: a slot 3 times deeper than its opening, sunlit only where the sun runs along it, and reached by the sky through its opening. They sit 8 and 7 m apart, 0.6 to 2.4 m wide, on the joint set whose trace runs within about 30 deg of the fall line. It also has joint-block facets (8 x 7 x 6 m, +-0.3 rad, slope variance into sigma2).
  - At 6 km both change the bands by under 0.005, and the rest composite dominates. Cost: geology p50 0.267 ms at vv014 (L40S, shared lock).
  - ADR 0029 (Proposed): `qz_niche`, crack and ledge niches for crowns on rock, agreed in shape with forest1. Gallery 1065.
- 2026-12-12 (claude-agent-rock1): merged main (terrain-0025, ADR 0028).
  - The resolve's rock bindings moved from 21..23 to 22..24, because terrain.normal is 21.
  - `geology.rock_material` now reads terrain.normal and uses it as the base under the quartzite normal, with the depth normal as fallback.
  - The resolve's rock unmix and rock shading divide by a shade at that same normal, because terrain shaded `surface_ldr` with it.
  - vv014 `--rock`: rock 24.5% (24.3 before), rock L 67.8 (68.1), p95/p5 26.2 (26.4). The rest of the frame changes with main's own merges.
  - Owner view, default and full flags: the branch differs from main by less than main differs from itself between two runs. Default: mean 0.004 vs 0.006 DN. Full: 0.133 vs 0.134 against one main run and 0.003 against the other. Max 2 DN default. Byte identity is not possible because main is not run-to-run deterministic (1.7% of pixels default, 35% full, L40S).
- 2026-12-12 (claude-agent-rock1): `qz_niche` (ADR 0029) for crowns on rock (the lead after 1102: crowns on the face read as an even scatter).
  - The Slang include is `shaders/rock_niche_frame.slang` plus `rock_niche.slang`. The f64 twin is `src/niche.rs` (`niche_frame`, `qz_niche`, `niche_mean`).
  - niche = b + (1 - b) x the share of the nearest open crack inside a 3.5 m root zone. These are the material's cracks: `qz_crack_terms` is now one function shared by the material and the niche.
  - The mean is the per-orientation expectation. The per-set hit means are measured: 0.994 and 1.010 x root / spacing. The floor of 0.4 keeps niche / mean at most 2.5.
  - `niche_mean_holds` (200,000 points per face, A and B faces): mean ratio 1.0000. `niche_gpu_matches_twin` (4,096 points, L40S): max |niche difference| 0.0003.
  - Found while writing the twin: hashed crack, bed, package and block indices came from phases reduced at the camera, so a point's pattern jumped when the camera crossed a 96 to 224 m reduction boundary. Every hashed index is now taken modulo its cells per period (`qz_wrap`).
  - vv014 `--rock` is unchanged: rock 24.5%, L 67.7, p95/p5 26.0 (26.2). geology p50 0.273 ms (L40S, shared lock, not a timing run).
- 2026-12-12 (claude-agent-rock1): cost cut, step 1. Timings are L40S p50 under a shared lock, not timing runs.
  - Per pass at vv014, before: geology.rock 0.078 ms, rock_material 0.186 ms.
  - The term switches (`STW_QZ_OFF`) now skip their work, so they measure cost: joints 0.051, varnish 0.036, cracks 0.024, lichen 0.017, grain 0 (0.048 at the west face).
  - Exact cuts: noises with zero footprint weight skipped; terrain.normal for the footprint (instead of a four-tap depth normal); no material stores where rock_unmix is invalid (ADR 0025 decision 5 text amended).
  - Derived masks: the B joint mask and both major-joint masks come from noise derivatives. QZ_DMASK 0.3834 and the mask mean 0.3238 are measured by `quartzite_derivative_masks`.
  - Result: vv014 0.264 to 0.191 ms, west face 0.307 to 0.250. The look is unchanged in crops (vv014 mean +0.03 DN).
  - At about 2x to the reference machine this is still about 2.5x the 0.15 ms slice. Options went to the lead: a separate line for the rock material, the ADR 0018 page bake, or fewer terms.
- 2026-12-12 (claude-agent-rock1): hillshade check for ADR 0027 (gallery 1105). The ledges are in the lidar and in terrain's L23 pages. At range, shading at the drawn mesh level loses them (ledge band 0.77 at L21, 0.35 at L19). terrain-0026 takes per-pixel data normals; geology_relief is parked.
- 2026-12-12 (claude-agent-rock1): class 1 f against lidar (forest1, 3DEP 2013). A calibration fitted on one window fails on another (NDVI rule: +0.18 on the east window), so it was reverted. ADR 0025 decision 7 (drafted): measured lidar cover and f from data-pipeline-0011, carried in `C18.cover` and `geology.rock`.w.
- 2026-12-12 (geology-0004, claude-agent-rock1): field v20 from lidar_canopy v2 cells_filled (2013 lidar plus forest1's prior): tree cover on all 77,875 front rock cells (C.cover 82 pages), f from measured cells only. Boundary step measured minus prior +0.015 (class 1 -0.032); no visible seam at vv014 or the west oblique (gallery 0748).
- 2026-12-12 (geology-0005, claude-agent-rock1): v20 is the default field (`RockField::default_dir`; was v2). Runtime files only on the desktop (`/data/stw/derived/geology/rock/v20`, 100 MB: index, R12 to R18 pages, C.cover, M18.masks; the 110 MB build diagnostic `diag.npz` stays on the pod). `--rock` is off by default, also with `--stand` (main.rs:433; the doc comment at main.rs:112 says otherwise), so default views are unchanged: owner view identical, vv014 within run noise (0.9% of pixels over 4 DN against 2.1% run to run), orbit_shots_check 6/6 ok. With `--rock`: vv014 24.7% of pixels change, owner view 1.2% (gallery 0820).
- 2026-12-12 (geology-0007, claude-agent-rock1): rock exposure is on by default with `--stand` (main.rs now matches the flag's doc comment; `--no-rock` disables). L40S, run 2 at full clock: gpu p99 vv014 4.59 ms (no-rock 4.30), west 4.19 ms; rock passes 0.21 ms (vv014) and 0.36 ms (west) p50. Owner view: 2.27% of pixels change, grey summits; still much less cliff than the photos (masks only on lidar pages, see geology-0006).
- 2026-12-12 (geology-0006, claude-agent-terrain5): calibrated sub-cell placement, behind `build_rock.py --subcell MODEL`, field v21 on the pod.
  - **Data:** 1 m 2013 lidar labels on 81 tiles (`tools/subcell_labels.py`, `lidar_canopy/v2/chm1m`).
  - **Fit:** P(bare | slope, aspect, TPI and curvature at 7/15/30 m), with the 39 m bare share as offset (`tools/subcell_fit.py`).
  - **Held-out placement** (22 tiles): within-cell IoU 0.611, against 0.549 for q and 0.564 for random. q places bare ground worse than chance.
  - **Owner view:** neither extending the masks (v21q) nor P placement (v21) moves the bands beyond twin 1-2 px +0.0016. At lone the footprint is one cell or more, so the sub-cell pattern cannot show.
  - **Lone f, independent check** (2018 Central QL1 lidar, 5,694 cells, `tools/subcell_validate_f.py`): f mean 0.17 against bare 0.66, rank correlation with bare -0.31, f 0.03 on cells over 0.8 bare. The cliff-share term of f misses granite slabs and talus. The 1 m cliff share on cells without lidar pages changes f only from 0.168 to 0.174.
  - **vv014:** measured-label placement scatters rock finely over bare ground, and the 2 to 8 px bands drop 8 to 13% against q.
  - **Rule 4 fix:** masks now keep exactly round(256 f) sub-cells. The field mean drift from interpolated thresholds goes from +4% (v20) to 0.0002 mean absolute.
  - Gallery 1373.
- 2026-12-12 (geology-0008, claude-agent-forest1): the valley views' bright-rock gap, decomposed before any change (`tools/slab_gap.py`, `tools/slab_arms.sh`). vv009 Y p95 0.70 is about 79% frame exposure (the render's sky just above the ridge is 0.73 to 0.75 of the photo's), about 0 sunlit-slope shading (sun el 67.5; the photo's brightest pixels are not more sun-facing), and at most 7% rock. Arms: end members x1.6 / x2.2 move p95 0.70 / 0.94 / 1.17 (linear); field v21q and rock1's v5 albedo change nothing beyond noise. Exposure-matched (ADR 0035 amendment 1) the acceptance holds with no rock change: p95 0.95 (vv009), 1.03 (vv001). The splib07 granitoid mineral mix bounds weathered granite at 0.40 luminance (now 0.183). Bare-granite f stays geology-0010's.
- 2026-12-12 (geology-0014, claude-agent-rockrelief): where the relief is lost from the valley, measured before adding any detail.
  - **vv014 (3 km): the lidar reaches the screen.** `tools/relief_budget.py` ray-casts the 1 m 3DEP DTM at the engine's camera and compares Lambert shading of the DTM normals (footprint-prefiltered) with `terrain.normal`: band power 1.04 / 1.04 / 1.02 / 1.01 / 1.00 at 0.5 to 16 px, correlation 0.80 to 0.996. The vv014 gap is not geometry delivery.
  - **vv001 (15 km, 10,325 px focal) and vv009: data filtered away by residency.** The valley floor seen at grazing incidence filled the cluster pool. vv001 drew its faces from level-17 stand-ins (14.9k, never resolving); vv009 had 3.5k stand-ins. Fixed in terrain's selection (incidence-aware split; terrain README log, terrain-0038 and terrain-0039 filed). vv001 now has 0 stand-ins and the faces at level 21, with ribs and crags (gallery 1960).
  - **Scores, main / forest1's anchor / anchor + split (class_gaps, score.py, --warm 400):**
    - vv001 rock texture 2-8 px: 0.44 / 0.36 / 0.54.
    - vv001 relief 4-16 px: 0.571 / 0.525 / 0.615.
    - vv009 and vv014 unchanged by the split.
  - **Larger page and tile pools (32k each):** move vv001's bands by under 1%. Not kept.
  - **Within-rock albedo** is about 1% log-Y std per octave on NAIP (forest1). The remaining vv001 texture gap (about 0.5 in every class) is rock/vegetation mixing at 3 to 12 m.
  - **The vv001 squares** are class-1 cells (per-cell rest class in `rock_unmix`), not the rock cover. The anchor removes most of the level step; faint cell outlines remain.


### 2026-12-12, geology-0012, Olympus candidate

Breaking both scales of quartzite steps removed the long stripes on shot 4700. Big Cottonwood repeat peak fell from 0.372 to 0.013 (geology/tools/bed_stripes.py), but crop display luma rose from 118 to 144. Unverified mean reflectance, shimmer, bed distribution and performance. See journal before adoption.
### 2026-12-19, Olympus close weathering trial

[Proposed ADR 0084](../../docs/decisions/0084-olympus-weathered-rock.md).
With the new L26 pages the opt-in weathering, slope filter and chip tilt
changed the horizontal to vertical gradient ratio at 1.5 m from 2.88 to
1.60 at 01:40 UTC. This measures streak direction only. [Gallery 48](../../gallery/2026-12-19/index.md)
still shows visible chip outlines. Six geology unit tests passed after
the facet change. The extra 27-cell search needs a valid budget run.

### 2026-12-24, swarm lane terrain-b: the fractured face

[ADR 0093](../../docs/decisions/0093-fractured-rock-face.md). `rockface.slang` replaces the quartzite terms by six levels of blocks (32 m to 6 cm, lying in the measured bedding) for every lithology; `outcrop_cover` replaces the contour edge. Four blind reviews against photos, four wins (air, near, mid, vv014 face). L40S p50 in shared runs, indicative only: material 0.21 ms at vv014 (was 0.11), 0.49 ms at 20 m from the rock (was 0.29); placement 0.10 and 0.17 ms. Two costs worth remembering: a level loop indexing `static const` tables took 6.5 ms where the same code unrolled takes 0.5, and pinning rock to the 30 m albedo drew the blue-white streaks on walls. Still missing: long continuous fall-line cracks on the vv014 face, displaced blocks close up.

### 2026-12-24, swarm lane scout-fracture: the joint network

`src/joints.rs` and its twin `shaders/joints.slang` cut rock by three sets of planes (dip joints, strike joints, beds), hierarchically from 64 m to 0.1 m. A block is split only inside itself, so a younger joint always ends on an older one. One walk returns height, slope, opening, occlusion, step shadow, tones and a block hash per level. `STW_QZ_WEATHERED=3` lets it draw the 64, 20 and 6 m blocks (since 2026-12-25 also the 1.6 m ones) and leaves the rest to the cells of ADR 0093.

Measured by `tools/joint_survey.py`: 48 mapped bedding symbols within 2 km average dip 48.4 toward 338.0 (UGS M-285DM); the lidar's dominant steep plane within 1.5 km dips 52.7 toward 340.1, so the great slabs are bedding planes. Along strike a cleft deeper than 0.3 m crosses the slabs every 36 m, deeper than 1 m every 102 to 188 m. The network gives one over 0.1 m wide every 62 m and over 0.33 m every 206 m.

Learned the hard way:

- A joint lying along the surface has zero width. The slope of its wall was 0/0, and the face got black patches. The twin test passed, because every comparison with NaN is false. It now counts NaN as a miss.
- The whole network down to 0.1 m reads as smooth hide at 20 m. Planar joints carry the large shapes; the cells carry the surface.
- Shut joints need a dark groove. With only a step they read as pale raised seams.

### 2026-12-24, no 38 m squares (view-ridge lane)

Straight cut edges between rock and plants came from two values stored per 38 m cell: the rest class and the rock type. `sample_level` now takes them by a noisy vote of the four cells around the point, so a border wanders by about 10 m. The resolve no longer fills a class 1 cell (trees on rock) with rock: the outcrop's cover splits it into rock and pockets of soil and brush. Blind review for new, both changes together; the vote alone leaves the square plates and only roughens their edges. The tree map still reads the raw class of the cell, which only moves single trees.

### 2026-12-25, swarm lane terrain-b: the joint network draws the rock face

[ADR 0159](../../docs/decisions/0159-joint-network-rock-face.md) (Proposed). `STW_QZ_WEATHERED=3` is now the default: the 64, 20, 6 and 1.6 m blocks come from `joints.slang`, with steps, cast shadows and ledges; `=2` is the face of ADR 0093. Colour and outcrop cover are unchanged.

- The clay look at vv014 had two causes: two octaves of smooth noise at 3 to 12 pixels over everything, and steps of only 0.14 m at the 6 m blocks. The noise became flat chips, the steps 3 m at most.
- Joints that stray by more than about 7 % of their spacing look like worms from 300 m. Ruled joints look like masonry.
- A step has no parallax in a material. A 2 m step seen from 20 m is black paint, so steps fade where a block is over 250 pixels wide. Their mean shade stays.
- Tone or stain that changes from block to block reads as a patched wall. One rock colour, with iron in zones that ignore the joints, is nearer to the photos.
- Not solved: silhouettes do not move, the pleats of the survey mesh still show from the air, and the photo has far more dark cracks of 1 to 3 m.

### 2026-12-25, swarm lane joint-union: one network for surface and geometry

`src/blocks.rs` is the interface for layers that build rock as geometry: `Network::roots` and `Block::split` walk the blocks of the drawn network, `place` says where a point of a block lies in the ground, `at` asks what the surface draws at a point (block ids, sizes, distance to the nearest joint per level). `joints.slang` gives the same distances as `near`. Terrain pages of a `rock1` set already hold the 64 and 20 m blocks: then neither the material (`JnIn::big` = 0) nor the wall blocks add height at those levels (compiled only, neither tested nor rendered: no such page set was on the pod).

### 2026-12-24, swarm lane view-olympus: scrub over the lower ribs

[ADR 0120](../../docs/decisions/0120-scrub-over-the-lower-ribs.md) (Proposed). Below a ragged line at 2,170 to 2,380 m, bedrock cells on slopes under about 50 deg keep only the hard beds; brush and slope cover fill the rest. Five tries, blind against the photo each time: strong versions lost ("zebra strips", white slivers), whole walls and noise that only buries rock are what works. Two colour faults fixed on the way: rock over dark plants went lime, because `min(a_rock / rho, 8)` cut its blue first, and class 0 rock used the p95 end member unscaled (now 0.81 of it). `STW_RIB_SCRUB=0` turns the cover part off. Not solved: outcrop edges are one hard cut (a real margin is 2 to 10 m of grass, rubble and single bushes), and slabs below the line lost their small conifers.
