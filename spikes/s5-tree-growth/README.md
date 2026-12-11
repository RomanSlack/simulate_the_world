# Spike S5: deterministic tree growth (subalpine fir)

Task: [tasks/spikes/s5-tree-growth-simulation.md](../../tasks/spikes/s5-tree-growth-simulation.md). Feeds [ADR 0007](../../docs/decisions/0007-world-state-change-layer.md) and the Two Trees milestone ([ROADMAP.md](../../docs/ROADMAP.md)).

Question: can a growth simulation produce a believable individual conifer from a seed and its environment, deterministically, at a cost that allows promoting trees on demand? What does it cost, how big is the result, and how big is the event that reproduces it?

## Answer in numbers

Machine: reference i7-11700 (16 logical cores), CPU only, **heavily loaded by unrelated work: load average 19 to 27 during the recorded run** (19.4 at start, 20.3 at end; earlier runs at load 30 to 33 were up to about 40% slower). Timings are medians of 5 runs for the single tree, 1 run for the per-year series. Raw numbers: [results.json](results.json).

| What | Result |
|---|---|
| Grow one open-grown fir to 10 / 40 / 80 years, 1 thread | **0.013 / 0.064 / 0.39 s** |
| Same, 16 threads | 0.017 / 0.091 / 0.44 s (no speedup, see below) |
| 5x5 stand (25 trees, shared light) to 80 years, 1 thread | 5.2 s (light grid 1.1 s, trees 4.1 s) |
| Same, 16 threads | 2.2 s (2.4x) |
| Cost of one year at age 80 | 13 ms (1 tree), 162 ms (stand, 1 thread), 52 ms (stand, 16 threads) |
| Tree at 80 years | 14.2 m tall, DBH 29.6 cm, crown radius 3.3 m (incl. branches lying on the ground), **103,043 branch segments**, 22,121 live buds |
| Grown structure, raw (24 B/segment) | **2.47 MB**; zstd -19: 1.36 MB |
| Compact render format (12.2 B/segment, 0.1 mm lossy) | 1.25 MB; zstd -19: **0.59 MB** (5.7 B/segment) |
| Event log entry that reproduces it | **140 B JSON, 78 B binary** (5x5 stand: 715 B JSON, 462 B binary) |
| Replay exactness | identical blake3 over every node and bud: twice from the decoded log entry, and on 1, 2, 7, 16 threads (test); also 1, 12 and 16 threads in the bench runs |

The event is about 7,500 times smaller than the compressed geometry it reproduces, and 32,000 times smaller than raw.

## Visuals

- `gallery/2026-12-10/120-s5-tree-ages.png`: the same tree at 10, 40, 80 years (orthographic side view, each panel at its own scale).
- `gallery/2026-12-10/120-s5-stand-5x5.png`: the 5x5 stand at 80 years, side and top view.
- `gallery/2026-12-10/120-s5-cost-vs-age.png`: cumulative wall time and segment count vs age, single tree and stand.

Rendering is a matplotlib line plot: wood as brown lines with width equal to the pipe-model diameter, shoots younger than the needle retention age as a dark green band about 5 cm wide (narrower on short shoots) standing in for needles. It is a diagnostic view, not a render.

## Model

Pure Rust, CPU, `src/lib.rs` (about 1,000 lines). Year-by-year cycle per stand:

1. **Light.** Every foliated shoot (younger than 10 years) deposits its length in mm into a shared 0.2 m voxel grid (integer atomic adds). Shadow propagates downward as a 45 degree cone: `S(z) = C(z) + blur3x3(S(z+1))`, integer, mass conserving, so `S` approximates the foliage per column area seen looking up. Light at a bud is Beer-Lambert, `light = full * r^(S/64 mm)` with `r = 1000/1024` from an integer table. This replaces the pyramid of Palubicki et al. 2009 (first tried, see "Changed during the spike").
2. **Shedding** (Palubicki et al. 2009): a lateral branch at least 3 years old whose collected light is below 1.5% of full light per segment is removed with its subtree.
3. **Vigour allocation** (Borchert and Honda 1984, as used by Palubicki et al. 2009): light is summed basipetally, then a base resource is split acropetally at every node between the continuing axis and the laterals with apical control lambda = 0.56. Integer (u128) arithmetic.
4. **Leader extension** = species potential for this age x light modifier at the leader (clamped 0.2 to 1) x per-tree site vigour (0.85 to 1.15 from an integer hash of the tree key, so a stand differentiates). Every other bud's shoot length = its vigour relative to the leader's x leader length, capped per order (60, 40, 25 mm for orders 1, 2, 3).
5. **Bud fate:** a bud breaks if its shoot would be at least 6 mm and `hash(tree, year, bud id) mod 1000 < p(order)` (100, 90, 70, 45%). Otherwise it stays dormant; after 3 dormant years it dies.
6. **Shoot construction:** segments of at most 15 cm; leader with strong orthotropism, laterals with gravitropic droop increasing with order; per-segment jitter from hashes. The leader sets a whorl of 3 to 5 first-order buds at its tip (fewer on weak shoots: one bud per 12 mm of shoot), plus 0 to 2 internodal buds on shoots over 15 cm. Branch shoots fork in their own horizontal plane (2 laterals on shoots over 40 mm, 1 over 20 mm, none below): the flat sprays of a fir. Maximum order 3. Branches that reach the ground run along it.
7. **Radii:** pipe model with the da Vinci exponent 2 (Shinozaki et al. 1964; Eloy 2011): every tip carries 1.2 mm of radius; a segment's area is the sum of its children's; wood never shrinks.

Space colonization (Runions, Lane and Prusinkiewicz 2007) is **not** used. Its attraction points model competition for space, which suits broad crowns; a fir's shape comes from strong apical control and annual whorls, and light competition between neighbours is the effect the task asked for. Palubicki et al. 2009 present shadow propagation and space colonization as interchangeable environment models; shadow propagation needs no point sampling, so no discrete "which attraction points" decision exists in this model.

### Species parameters (Abies lasiocarpa) and sources

| Parameter | Value | Source or basis |
|---|---|---|
| Potential leader growth | 20 mm/yr at age 0, 50 at 15, 120 at 25, 220 at 40, 240 at 60, 220 at 80 (linear between) | **Calibrated estimate**, not fitted to a published curve. Anchors: first 10 to 15 years under 2.5 cm/yr at high elevation, 8.1 to 11.4 cm/yr at lower elevations; "4 to 5 ft (1.2 to 1.5 m) in 20 to 40 years" under favorable conditions; mature closed-forest trees 14 to 30 m (Alexander, Shearer and Shepperd 1990, *Silvics of North America*, USDA Agric. Handbook 654, [subalpine fir](https://research.fs.usda.gov/silvics/subalpine-fir)). Result: 0.86 m at 20 y, 2.1 m at 30, 4.1 m at 40, 14.2 m at 80 (+vigour). Height growth on a site-index curve (BC uses height at breast-height age 50, Klinka et al.) would be the proper next step. |
| Crown form | narrow conical crown, spike-like top; open-grown trees keep drooping lower branches to the ground | Silvics (above); [FEIS Abies lasiocarpa](https://research.fs.usda.gov/feis/species-reviews/abilas) (Alexander 1987; Henderson 1982) |
| Whorl size 3 to 5, internodal 0 to 2 | | **UNVERIFIED**, general Abies architecture, not checked against a measured source |
| Needle retention 10 years | | **UNVERIFIED** estimate; FEIS and Silvics give needle length (2.5 to 3 cm) but no retention |
| Foliage optical depth | 0.05 m2 needle area per m of shoot, k x clumping = 0.3 | **estimate** |
| Shade tolerance | lower branches survive at low light (shed below 1.5% of full light per segment) | Silvics: very shade tolerant where it grows with spruce |
| Elevation | Wasatch subalpine zone ~9,000 to 10,500 ft, with Engelmann spruce ([03-earth-data](../../docs/research/03-earth-data-salt-lake-valley.md)); 8,000 to 11,500 ft in WY/UT/CO (Silvics) | |

Literature: Runions A., Lane B., Prusinkiewicz P. 2007, *Modeling trees with a space colonization algorithm*, Eurographics Workshop on Natural Phenomena. Palubicki W. et al. 2009, *Self-organizing tree models for image synthesis*, ACM TOG 28(3) (SIGGRAPH). Borchert R., Honda H. 1984, *Control of development in the bifurcating branch system of Tabebuia rosea*, Bot. Gaz. 145. Shinozaki K. et al. 1964, *A quantitative analysis of plant form: the pipe model theory*, Jap. J. Ecol. 14. Eloy C. 2011, *Leonardo's rule, self-similarity, and wind-induced stresses in trees*, PRL 107.

## Determinism

AGENTS.md rule 3 and ADR 0007 point 4. How the code keeps replay bit-exact:

- **Randomness only from integer hashing:** `hash4(tree key, year, bud id, salt)` (splitmix64 finalizer chain) for bud break, whorl size and phase, internodal buds, branch angles, fork side, and segment jitter. Bud ids are assigned sequentially in a deterministic stitch order. The tree key is `mix64(seed ^ mix64(address))`.
- **Environment enters decisions as integers:** foliage per voxel (integer mm, atomic adds, commutative so any thread order gives the same sum), shadow (integer blur), light (integer table), vigour (u128 integer Borchert-Honda). Bud fate compares integers only.
- **Positions are integer micrometres.** Directions are f64 computed only with + - * / sqrt (correctly rounded in IEEE 754) and a Taylor-series sin/cos of an integer binary angle (no libm), then rounded to integer positions. Voxel lookup is integer division of integer positions. No float reduction runs in parallel.
- **Parallel work** is either a per-element map collected in input order (rayon preserves order), or integer atomic adds. New nodes and buds are stitched sequentially.

Literal reading of "never from float positions": the light that drives bud fate depends on where shoots are, and shoot positions come from float directions. That is unavoidable for any environment-driven model. What the design guarantees is that the float part uses only operations that are bit-reproducible on IEEE 754 hardware without fast-math, and that it is quantized to integers before any decision. **Not tested:** a second machine or CPU architecture (ARM), and a GPU port. A GPU port would need the same discipline (no fused multiply-add contraction, own sin/cos), which WGSL does not guarantee; ADR 0007's "bit-exact across GPU vendors" risk is still open for GPU growth.

Proof: `tests/replay.rs` grows a 3x3 stand for 45 years (thousands of bud decisions, shading and shedding), encodes the event to bytes, decodes it, and checks that the blake3 over every node and bud is identical on 1, 2, 7 and 16 threads. A second test checks that a different seed or address gives a different tree. The bench also prints the hash per run: identical across 1, 12 and 16 threads for every age and for the stand.

## Cost scaling and threads

- **One tree does not speed up with threads** (0.39 s on 1 thread vs 0.44 s on 16 at 80 years). A year is 1 to 13 ms of work, and most of it is inherently sequential passes over the branch graph (basipetal and acropetal allocation, stitching, pipe model). Parallelising the light grid per layer made it slower under load (2.6 s vs 1.5 s for the stand), so the grid propagation is sequential now. Parallelism pays across trees: the stand runs 2.4x faster on 16 threads, and independent promoted trees would scale nearly linearly.
- **Neighbours.** A tree in a 5x5 stand at 2.5 m spacing costs 0.21 s per tree (5.2 s / 25) on one thread, less than an open-grown tree (0.34 s in the same run), because competition cuts its structure: 21k to 70k segments per tree (median 39k, centre tree 31k) vs 103k open grown. The light grid grows with stand area (1.15 M cells vs 0.22 M) and costs about 22% of stand time on one thread.
- **But replaying one tree in a stand needs the whole stand**: its shape depends on its neighbours' shade. Rebuilding the centre tree costs 2.2 s (16 threads) to 5.2 s (1 thread), 6 to 15 times a lone tree.
- Competition works qualitatively: in the stand, heights spread from 10.7 to 14.1 m (site vigour plus suppression), DBH 18.6 to 26.9 cm, the centre tree stopped adding structure (31,470 segments at 70 years, 31,236 at 80, while the lone tree went from 74k to 103k), and 492,000 branches were shed over 80 years in the stand vs 27,000 for the lone tree.

## Is it a real conifer? (critical)

What works: at 40 and 80 years the silhouette is recognisably an Abies: an excurrent spire with annual whorls, a narrow crown (crown radius / height 0.23 open grown, 0.20 median in the stand), branches angled up near the top and drooping lower down, flat sprays, and crowns that recede and thin in the stand.

What is wrong or missing, in order of how much it would show:

- **Too sparse.** The 80-year crown is see-through, with long bare arcs of wood in the lower half. A real subalpine fir is dense and nearly opaque, especially open grown with a full skirt to the ground. Likely causes: no reiteration from dormant buds on old wood (interior refoliation), the order-3 cap, and a needle retention of 10 years that is a guess.
- **Too regular.** Tiers are evenly spaced and every whorl is similar; real trees vary year to year with weather (every year here gets the same potential growth), lose leaders, and grow multiple tops.
- **No needles, bark, cones, buds or roots.** Needles are a 5 cm green band. Missing: the purple upright cones near the top, smooth grey bark with resin blisters on young stems, the shallow root plate.
- **No reiteration or damage.** The leader never dies, so no replacement leaders, forks, flagging or krummholz at treeline; no snow breakage, windthrow, budworm, heart rot, or fire scars. All are central to how subalpine fir actually looks in the Wasatch.
- **Dead branches vanish instantly.** Silvics: lower limbs persist after death. Shed branches should stay as dead snags for years.
- **Wood does not bend.** Positions are fixed when a shoot grows, so old branches never sag under their own weight or snow; droop is faked by tropism at creation. Branches that reach the ground just run along it; real ones may layer (root), which subalpine fir does at treeline.
- **Flat ground, no phototropism.** Light only changes vigour, not direction: no leaning into gaps, no slope effects.
- **Trunk taper** from the pure pipe model is plausible at breast height (29.6 cm at 14 m open grown) but stalls when the crown stops growing; no secondary growth model.

## Limits of this spike

- Calibration is by eye against the sources above, one species, one site; no fit to measured tree architecture (TLS scans of subalpine fir would be the evaluation data).
- Timings on a machine at load 19 to 33 vary by about +-40% between runs; relative comparisons within one run are fair.
- The tree is grown on flat ground at the origin, not on Twin Peaks terrain; snow, slope and wind are absent.
- The compact format is a rendering format, lossy at 0.1 mm; the raw format is what the hash covers.

## Verdict

**For ADR 0007: supported, with two amendments.**

1. Storing inputs instead of geometry is right: 78 to 140 B per event vs 0.6 to 2.5 MB of geometry for a single tree without needles. The ADR's "0.1 to 10 MB" estimate holds (2.5 MB raw at 80 years), and needles must be generated at render time from shoots, never stored.
2. Replay is cheap: 0.4 s of one core for an 80-year tree, so promoting a tree on demand is fine, and a cache keyed by `hash(address, log prefix, sim version)` only needs to hold recently visited trees.
3. **Amendment: growth events must be keyed by the patch (stand), not by the tree**, whenever neighbours compete for light. A tree's shape depends on its neighbours; a per-tree event is not self-contained. Either the event lists the stand members (as here), or the simulation treats non-promoted neighbours as fixed recipe-generated light obstacles (then the recipe generator becomes part of the replay contract and must be versioned with it).
4. **Amendment: the simulation version must pin every parameter.** Every calibration change in this spike changed every hash. "trees-conifer/growth@N" has to cover species tables, not just code.
5. Cross-machine bit-exactness is designed for (integer decisions, IEEE basic ops, no libm), but only tested across thread counts on one x86 machine. GPU growth remains the open risk; keep growth on the CPU.

**For Two Trees: go.** Two individually grown firs replay in under a second each on one core, are bit-exact, and their events are a few hundred bytes. What Two Trees still needs before it looks like reality: the density and reiteration fixes above, needles and bark at render time, terrain and slope, and a real calibration against measured trees. "Precisely grown" for the milestone should mean "exactly replayable", not yet "botanically accurate".

## Rerun

```sh
cd spikes/s5-tree-growth
cargo test --release                                 # replay exactness, ~3 s
cargo run --release -- grow 80 1                     # one tree, stats per decade, exports out/seg-n1-y*.bin
cargo run --release -- grow 80 5                     # 5x5 stand, exports out/seg-n5-y*.bin
cargo run --release -- bench                         # timings, sizes (needs the zstd CLI), out/results.json (~1 min)
cargo run --release -- bench --quick                 # 10 and 40 years only, one rep (~5 s)
/data/stw/.venv/bin/python plot.py                   # out/120-s5-*.png
```

## Changed during the spike

- First light model: the Palubicki shadow pyramid (depth 8 voxels, geometric decay) with one unit of shadow per segment. Small trees shaded themselves to death (all segments in one 0.25 m voxel), and in the stand, foliage more than about 1.2 m above a bud cast no shade at all, so there was no crown recession. Weighting by shoot length fixed the first; replacing the pyramid with the mass-conserving cone blur and Beer-Lambert light fixed the second (the centre tree of the stand went from about 70% of an open-grown tree's segment count to 30%).
- Weak shoots now make fewer lateral buds (bud number proportional to shoot length). Without that, seedlings were 0.2 m tall with 400 segments.
