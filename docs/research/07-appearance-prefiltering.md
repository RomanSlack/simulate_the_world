# 07: Appearance prefiltering for masses (forests, meadows, shrubland, gravel, snow, clouds)

Research date: 2026-12-10. Author: claude-agent-prefilter. Task: [bench-0011](../../tasks/bench/0011-appearance-prefiltering-research.md). Readers: spikes S12 (forest), S13 (meadow), S10 (ground), `ecology`, `lighting-gi`, `clouds`, and every future plant, ground and snow layer. Builds on [research 02](02-multiscale-rendering.md) (TL;DR point 4, "appearance consistency across LOD"), [S7](../../spikes/s7-consistency/README.md) (consistency metric, roughness darkening), [S8](../../spikes/s8-blade-to-cells/README.md) (one surface function read by two representations), [ecology](../../layers/ecology/README.md) (statistics flow, far-field kernels) and [lighting-gi](../../layers/lighting-gi/README.md) (Decision 4: every occluder scale counted once). The contract it proposes is drafted as [ADR 0010](../decisions/0010-appearance-prefiltering-contract.md) (Proposed).

Markers as in research 02: **PROVEN** (shipped or widely reproduced), **DEMONSTRATED** (paper or demo with numbers), **SPECULATIVE** (no prior art at this scale), **UNVERIFIED** (secondary source only, or from memory and not re-read in the primary source today). Computed numbers use the engine's camera: 1920x1080, 60 degree vertical field of view, 935 px per radian, so one pixel at distance d covers d / 935.

---

## TL;DR

1. **A mass is a set of elements too small or too many to draw, whose combined effect on light must survive simplification.** What has to survive is not "mean albedo" but four functions of sun and view direction over a pixel footprint: the reflected radiance response R(sun, view), the directional coverage C(view) (how much of what is behind is hidden), the sun transmittance T(sun) (how much of the beam gets through to what is below), and the joint visibility J(sun, view) (how much of what is below is both seen and sunlit). J is what makes the **hotspot**: for a fir stand of LAI 6 with the sun 60 degrees high, the sunlit ground visible from the sun's own direction is 0.125 of the area, but 0.016 if sun and view gaps were independent, a factor of **8** (computed below). Any representation that loses the correlation between camera and sun visibility loses the hotspot, and the hotspot is 16 to 80 px wide on our screen.
2. **The literature splits cleanly by what kind of mass it is.** Opaque surface masses (gravel, scree, soil, snow surface, terrain detail) are solved by normal-distribution prefiltering with consistent masking-shadowing (LEAN, LEADR, Smith), plus an opposition term for gaps between particles. Porous masses (forest, shrubland, meadow) need volumetric aggregates that preserve directional coverage and correlated visibility (SGGX microflakes, Loubet and Neyret's hybrid mesh-volume LoDs and their self-shadowing microflakes, non-exponential transmittance, neural correlation-aware LoD) and, at the far end, canopy reflectance models from remote sensing (GORT for discrete crowns, SAIL for turbid layers, spectral invariants for multiple scattering, hotspot-corrected kernels). Media (clouds) need the transmittance of the mean replaced by the mean of the transmittance (the plane-parallel bias: effective optical depth about 0.7 of the mean for stratocumulus, Cahalan 1994).
3. **So one contract does not fit all masses as a list of statistics, but one contract does fit as a form.** ADR 0010 proposes a common core (preserve R, C, T, J against a brute-force reference at each level's switch distance; count every occluder scale once; never bake the sun; one representation per element at full weight; per-element transitions chosen by integer hash; LOD state a pure function of camera and time; a shared band-limited wind function) and three statistic sets: **surface**, **porous**, **medium**. Each mass declares its set.
4. **Recommended chains (detail in section 9):**
   - **Forest (S12):** needles (to about 5 m), shoot-level aggregates (to about 140 m), per-tree hybrid of branch cluster meshes plus SGGX foliage voxels (to about 1.5 km), per-tree **GORT crown** (an ellipsoid or cone of turbid medium with analytic optical depth, to about 6 km), then ecology's stand material. Not octahedral impostors, except as a measured fallback: impostors bake view sampling and cannot give correct self-shadowing for a moving sun.
   - **Meadow (S13):** blades, then hash-pruned blades with area and contrast compensation (Cook et al. 2007), then a canopy-layer material with a SAIL-type closed form (hotspot included) and wind-tilted leaf-angle distribution, then ecology's material.
   - **Shrubland:** the forest path scaled down (sagebrush crowns are 1 px at 935 m). Sagebrush covers most of the valley floor on the Dive's descent and has no spike; it should reuse S12's GORT-crown level.
   - **Gravel and scree (S10):** explicit clasts while 2 to 4 px or more, then LEADR-style slope statistics from the measured size distribution with Smith masking-shadowing and a shadow-hiding opposition term, then the terrain material carrying the total omitted slope variance (the fix for S7's -0.14 to -0.22 levels per split darkening).
   - **Snow:** always an aggregate beyond about 0.5 m (grains 0.1 to 1 mm); asymptotic radiative transfer BRDF, glints filtered by footprint with energy conserved into the specular lobe, sastrugi as LEAN, and under trees seen through J, not through C alone.
   - **Clouds:** keep one density function; correct extinction for dropped octaves, and test transmittance as well as reflectance between bands.
5. **Ecology's far-field kernel needs one change:** RossThick-LiSparse underestimates the hotspot (ecology open question 9). The hotspot-corrected Ross-Li-Maignan form (Maignan, Bréon and Lacaze 2004) keeps the model linear, so the pyramid stays exact; better still, use a hotspot kernel whose width comes from the known stand structure, since measured hotspot half-widths range 1 to 5 degrees over forests (Bréon et al. 2002).
6. **Verification:** two kinds of brute-force reference. Near bands (up to about 1 km): the same camera, finest LOD everywhere, supersampled. Far bands: a periodic stand tile rendered as an in-silico goniometer over a fixed set of sun and view directions, the method remote sensing uses to validate canopy models (RAMI, Widlowski et al. 2007), compared on R, C, T, J. Plus S7's pop metric per handoff, a shimmer metric under wind, and a contrast-ratio check.

---

## 1. Why masses are their own problem

ARCHITECTURE section 4 states the consistency contract as "aggregating the children must reproduce the parent: height, coverage, mean albedo, normal distribution, transmittance." For terrain that list nearly works (S7). For masses it is incomplete in four ways, each with a measured or computed example:

1. **The aggregate's albedo is not the mean of the elements' albedo.** Light enters gaps, is shadowed and scattered several times. S7 already found the terrain version: unresolved roughness darkens each split by 0.14 to 0.22 8-bit levels, -3.0 levels over 20 levels, although mean albedo is unchanged. In a canopy the same effect is larger: a fir stand of needle albedo about 0.1 in green has a stand albedo of 0.05 to 0.15 including ground (Oke 1987, via ecology), and the ratio depends on sun angle.
2. **Coverage depends on direction.** Gap fraction P(theta) = exp(-G Omega LAI / cos theta) (Nilson 1971; Ross 1981). For the fir stand of the lighting-gi spec (LAI 6, clumping Omega 0.6, spherical leaf angles G = 0.5), computed:

   | View or sun zenith | 0 | 30 | 45 | 60 | 75 | 85 deg |
   |---|---|---|---|---|---|---|
   | Fir stand gap fraction | 0.165 | 0.125 | 0.078 | 0.027 | 0.001 | 0.000 |
   | Alpine grass, LAI 2, Omega 1 | 0.368 | 0.315 | | 0.135 | 0.021 | |

   From orbit (near nadir) 16% of the forest floor shows; along the Dive's low oblique approach (75 to 85 degrees) none does. A representation with one coverage number, or a billboard whose opacity does not change with elevation, is wrong at one end.
3. **Sun and view visibility are correlated.** At the antisolar point the camera sees exactly the gaps the sun shines through. For the fir stand with sun zenith 30 degrees, the sunlit, visible ground fraction at the hotspot is P(30) = 0.125; if the two gap events were independent it would be 0.125^2 = 0.016, so the ground term is 8x brighter at the hotspot. Measured from space, hotspot half-widths are mostly 1 to 2 degrees, 1 to 5 over forests and deserts, and the hotspot amplitude follows phase angle (Bréon, Maignan, Leroy and Grant 2002, JGR 107, POLDER at better than 0.5 degree resolution). Airborne POLDER over boreal forest saw maximum to minimum reflectance ratios of about 6 in the visible and 3 in the near infrared (Bréon et al. 1997, UNVERIFIED, from an abstract summary). One degree is 16.3 px on our screen, so the hotspot is a 16 to 80 px halo around the camera's antisolar point. Representations that compute camera coverage and sun shadowing independently (an exponential volume with independent transmittance, an impostor shadowed by a separate shadow proxy) lose it.
4. **Masses move.** Wind bends grass and sways trees. Up close that is displacement; far away it is a change in the orientation distribution of elements inside a pixel, visible as travelling bright and dark waves (honami) kilometres away. A far level that freezes the motion pops in time, and a far level that keeps per-element motion of sub-pixel elements shimmers.

**What the camera resolves** (computed, 935 px/rad):

| Element | Size | 4 px at | 1 px at |
|---|---|---|---|
| Fir needle width | 1.5 mm | 0.35 m | 1.4 m |
| Fir needle length | 2 cm | 4.7 m | 19 m |
| Fir shoot | 15 cm | 35 m | 140 m |
| Fir crown (S5 tree) | 6.6 m | 1.5 km | 6.2 km |
| Grass blade width (S8) | 3 mm | 0.7 m | 2.8 m |
| Grass blade length, tussock | 0.3 m | 70 m | 280 m |
| Sagebrush crown | 1 m | 234 m | 935 m |
| Pebble | 1 cm | 2.3 m | 9.4 m |
| Cobble | 10 cm | 23 m | 94 m |
| Boulder | 1 m | 234 m | 935 m |
| Snow grain | 0.5 mm | 0.12 m | 0.47 m |
| Sastrugi, sun cups | 0.3 m | 70 m | 280 m |

S12's acceptance runs from 16 km; trees are 0.39 px there, so the far end of S12 is ecology's material, not a tree representation.

**How small an error is visible.** One 8-bit sRGB level is a relative radiance change of 4.5% at code 40, 3.3% at code 60 (a dark forest), 1.7% at code 128 and 1.2% at code 180 (computed from the sRGB curve). S7's handoff gate of 0.5 levels is therefore 0.6% to 2% in radiance. A "3% reflectance" tolerance (the clouds and lighting-gi specs) is 1 to 2.5 levels: fine as an absolute accuracy against a reference, far too loose as a step between two LOD levels on screen. ADR 0010 keeps the two separate.

---

## 2. Theory: what a prefiltered level has to reproduce

For a footprint A on the ground (or a cell of the refinement tree) and directions to the sun omega_s and the camera omega_v, define, over the mass in A and the background behind or below it:

- **R_A(omega_s, omega_v)**: footprint-mean reflected radiance per unit solar irradiance, including all shadowing and multiple scattering inside the mass and with the background. This is the bidirectional reflectance factor of remote sensing, measured over A.
- **C_A(omega_v)**: fraction of camera rays through A that the mass stops before the background. 1 - C is the view gap fraction.
- **T_A(omega_s)**: fraction of the solar beam crossing A that reaches the background. It is what the mass casts on everything below and behind it.
- **J_A(omega_s, omega_v)**: fraction of the background in A that is both visible and sunlit. J >= (1 - C) T with equality only for uncorrelated media; J = T at the hotspot for a mass with no transmission through elements.
- For a medium, also the **transmission spectrum** (scattered light reaching the background), and for translucent elements the **back-lit radiance** (sun behind the mass).

Every prefiltering method in this note is a way to keep these functions while reducing cost. They are linear in the elements only in special cases: C and T are linear in projected area when elements do not overlap (sparse), R is linear in element albedo only at single scattering. That is why "average the parameters" fails and "average the rendered response" works, and why ADR 0010 measures rendered responses, not parameters.

Two structural facts follow:

1. **Exponential transmittance is the uncorrelated limit.** A turbid medium with independent elements has T = exp(-tau), and a camera ray and a sun ray through it see independent obstacles except where they share a path. Real masses are correlated (needles clump in shoots, shoots in whorls, whorls in crowns, crowns leave gaps): transmittance is higher than exp(-mean tau) and coverage lower. Remote sensing calls the correction the **clumping index** Omega (Nilson 1971; Chen and Black 1992), cloud physics calls it the **effective-thickness factor** chi (Cahalan et al. 1994, chi about 0.7 for stratocumulus with fractal parameter 0.5, albedo bias about 15%), and graphics calls it **non-exponential transmittance** (Vicini, Jakob and Kaplanyan 2021, SIGGRAPH, "silhouette bloating and light leaking" when opaque geometry is stored as volume density). Same phenomenon, three names. Every porous or medium level must carry it.
2. **Multiple scattering separates into structure and optics.** Canopy spectral invariants (Knyazikhin et al. 1998; Smolander and Stenberg 2003, 2005; Huang et al. 2007, RSE 106:106) write canopy scattering for element single-scattering albedo omega as roughly i0 omega (1 - p) / (1 - p omega), with i0 the fraction of incoming light intercepted and p the recollision probability, both wavelength-independent structure. Stenberg's approximation p = 1 - i0 / LAI (cited in later RSE work) ties p to quantities we already compute. Consequence for us: a bake should store structure (i0 and p per stand class, directional escape) separately from leaf optics, so phenology, snow on needles or a leaf-colour change does not need a rebake, and the NIR channel ecology wants for NDVI comes for free.

---

## 3. Surface prefiltering: normals, displacement, masking-shadowing

Applies to terrain detail, soil, gravel, scree, snow surfaces, bark, rock faces and the blade surface (S8).

| Method | What it preserves | Cost | Status |
|---|---|---|---|
| Toksvig 2005 (JGT) | Widens the specular lobe from the length of the averaged normal | One extra channel | PROVEN, used by S8 |
| LEAN mapping (Olano and Baker, I3D 2010) | First and second moments of slopes (E[x], E[y], E[x^2], E[y^2], E[xy]) in mip levels: exact linear filtering of a Beckmann lobe, anisotropy included | 5 values per texel | PROVEN |
| LEADR mapping (Dupuy, Heitz, Iehl, Poulin, Neyret, Ostromoukhov, SIGGRAPH Asia 2013) | LEAN plus displacement, with Smith masking-shadowing consistent with the displaced surface and a diffuse term: removes the darkening/brightening of filtered displacement | Real-time | DEMONSTRATED |
| Frequency-domain normal filtering (Han et al., SIGGRAPH 2007) | Mixtures of von Mises-Fisher lobes: multimodal NDFs (ridges, cell walls) | Several lobes | DEMONSTRATED |
| Shading-space NDF filtering (Kaplanyan, Hill, Patney, Lefohn, HPG 2016) | Adds the pixel footprint's normal variation to roughness at shading time: specular anti-aliasing for geometry that is not textured | A few ALU | PROVEN |
| Appearance-preserving displacement prefiltering (Wu, Zhao, Yan, Ramamoorthi, SIGGRAPH 2019, UNVERIFIED title from memory) | Precomputed effective BRDF per texel where LEADR's Gaussian assumption fails | Precompute | DEMONSTRATED |
| Survey | Bruneton and Neyret 2012, "A survey of nonlinear prefiltering methods for efficient and accurate surface shading", IEEE TVCG 18(2) | | |

Theory to keep: masking-shadowing (Heitz 2014, JCGT 3(2)) is the surface version of J. Smith's uncorrelated form underestimates the retro-reflection peak; for heightfields made of particles the gap between particles produces a **shadow-hiding opposition effect** (Hapke 1986, Icarus 67:264; coherent backscatter added in Hapke 2002, Icarus 157:523), which is the surface hotspot. Oren and Nayar's V-cavity model shows the same retro-reflection for rough diffuse surfaces.

**What this solves for us:** S7's drift. `terrain` knows the omitted octaves' slope variance analytically (amplitude table, now the measured spectrum of research 05), so the coarse node shades with that variance added (LEAN) and Smith masking-shadowing for its own light directions. S10's clasts are the next scale: a size distribution (sieve curve) gives the slope variance and the gap structure analytically. Neither has been measured yet; S7 named it as the next step.

---

## 4. Volume prefiltering: microflakes, SGGX, hybrid mesh-volume

Applies to foliage, grass beyond blade resolution, shrubs, and anything porous.

- **Microflake framework** (Jakob, Arbree, Moon, Bala, Marschner, SIGGRAPH 2010): an anisotropic medium of oriented flakes; extinction depends on direction through the projected area of the flake distribution. This is exactly G(omega) in the gap-fraction formula, so a microflake volume with the canopy's leaf angle distribution reproduces Ross's G-function.
- **SGGX** (Heitz, Dupuy, Crassin, Dachsbacher, SIGGRAPH 2015): the flake distribution as a 3x3 symmetric matrix S (6 numbers); projected area sigma(omega) = sqrt(omega^T S omega); linearly interpolable and mip-able; covers flat-leaf (surface-like) through needle (fibre-like) distributions; visible-normal sampling for specular and diffuse flakes. PROVEN in offline production, DEMONSTRATED in real time.
- **Downsampling scattering parameters** (Zhao, Wu, Ramamoorthi, Bala, SIGGRAPH Asia 2016): fits coarse anisotropic parameters so the coarse volume renders like the fine one, rather than averaging parameters.
- **Hybrid mesh-volume LoDs** (Loubet and Neyret 2017, CGF 36(2):431-442): per target resolution, detect surfaces larger than the resolution ("macroscopic"), simplify them with edge collapses and prefilter their NDF and albedo; voxelize everything sub-resolution into a heterogeneous microflake medium with an occlusion-preserving voxelization. Trunk and limbs stay meshes, twigs and leaves become volume, with the split moving with distance. The closest prior art to S12's chain. Limitation reported by Bako et al. 2023: the macro/micro classification is heuristic and can over-blur (moss on rock). Quantitative results not re-read today (HAL copy blocked automated access): UNVERIFIED.
- **Self-shadowing microflakes** (Loubet and Neyret 2018, CGF 37(2):111-121): adds parameters for sub-voxel self-shadowing with an anisotropic self-shadowing function and closed-form scattering coefficients and phase functions; coarse parameters come from local self-shadowing probabilities in the fine volume. This is the volume equivalent of LEADR's masking-shadowing: without it, downsampled foliage volumes are too bright inside and too transparent at silhouettes.
- **Sparse voxel octrees with prefiltered appearance** (Heitz and Neyret, HPG 2012) and GigaVoxels (Crassin et al. 2009): the occlusion-correlation problem in voxel mips stated explicitly.
- **Non-exponential transmittance** (Vicini, Jakob, Kaplanyan 2021, TOG 40(4)): a parametric model between linear (surface) and exponential (medium) transmittance, extended to heterogeneous media; listed applications include LOD prefiltering. Builds on Bitterli et al. 2018 (non-exponential RT framework).
- **Neural prefiltering:** Bako, Sen, Kaplanyan 2023 (TOG, "Deep Appearance Prefiltering"): per-scale appearance phase function plus a directional coverage mask, decoded from a latent; no source geometry at render time. Weier, Zirr, Kaplanyan, Yan, Slusallek 2023 (TOG 42(4), SIGGRAPH): two small networks on a sparse multi-level voxel grid, one for prefiltered appearance and one for point-to-point visibility, so correlation along rays is kept and light does not leak; 70 to 95% compression, about 25% quality gain over prior work, 10 to 20 minutes of training per network, interactive to real-time. Note what both chose to learn: **directional coverage and visibility**, i.e. C, T and J. That independently confirms the contract's choice of functions. For us, neural evaluation is unproven on wgpu (no tensor-core access, research 02) and training per asset clashes with live generation, so it is a later option for the bake, not the runtime.

**Cost reality.** UE 5.7's Nanite Voxels (below) are the only shipping real-time foliage volume known to us. Loubet's and Bako's methods were evaluated in offline path tracers. Real-time volumes per tree at 1 px per voxel are therefore DEMONSTRATED (UE) but not with self-shadowing microflakes.

---

## 5. Image-based and geometric LOD for aggregates

| Method | Strength | Weakness for us | Status |
|---|---|---|---|
| **Octahedral impostors** (Ryan Brucks, 2018 blog and Fortnite; Amplify Impostors) | One quad per tree; views on an octahedral grid with albedo, normal and depth per view; dynamic lighting from the normal channel | View interpolation blurs or ghosts; no correct self-shadowing for a moving sun (normals give n.l, not occlusion inside the crown); coverage per view is baked at bake resolution; one atlas per tree variant (we have per-instance variation from S5); shadows cast from a separate proxy break J. Technical details not re-read today (blog unreachable): UNVERIFIED | PROVEN |
| Billboard clouds (Décoret, Durand, Sillion, Dorsey, SIGGRAPH 2003; landscapes: Behrendt et al., EG 2005) | Few textured planes approximate a tree with parallax | Same lighting issues as impostors | DEMONSTRATED |
| Volumetric billboards (Decaudin and Neyret, CGF 2009); volumetric textures (Neyret 1998, TVCG) | Parallax and volume shading in slices | Fill rate | DEMONSTRATED |
| **Stochastic simplification of aggregate detail** (Cook, Halstead, Planck, Ryu, SIGGRAPH 2007, Pixar) | Prune elements randomly with distance; scale survivors' area to keep total area; compensate contrast so the variance between pixels is kept | Needs many elements per pixel for the noise to vanish | PROVEN (film) |
| Alpha-coverage-preserving mips (Castaño 2010, UNVERIFIED source title); hashed alpha testing (Wyman and McGuire, I3D 2017); stochastic transparency (Enderton et al., I3D 2010) | Keeps leaves from vanishing with distance; hashed alpha keeps distant alpha-tested geometry without more flicker | Coverage per pixel only, not per direction | PROVEN |
| **Nanite** (Karis, Stubbe, Wihlidal, SIGGRAPH 2021) | Cluster DAG, about 128-triangle clusters, simplification by error | Edge-collapse simplification of disconnected leaves loses area and silhouette (the aggregate problem) | PROVEN for solid meshes |
| **Nanite Foliage** (UE 5.7, experimental) | Assemblies (instanced parts), Skinning (wind through bones, about 100,000 bones in about 0.1 ms GPU; tighter bounds than world-position offset), **Voxels**: clusters voxelized into bricks of at most 128 4x4x4 voxels, "near pixel-sized", chosen per cluster when the voxel error is below the triangle error, rasterized front to back in depth buckets. Each voxel stores a **distribution of normals**; today one normal is picked stochastically per pixel (relies on temporal filtering), applying the distribution in shading is "a future release" | Their own docs: Virtual Shadow Map performance requires disabling animation at a distance; animation stops below a screen size (default 0.1 of object size); voxel lighting and shadows undocumented. Demo tree: 41 M triangles, 12 parts, 2,160 part instances, 850 bones; about 500,000 instances of trees of 1 to 10 M polygons; largest tree asset 3.5 GB to about 29 MB with assemblies (Epic docs, read today) | Shipped experimental |

Reading of the UE design against our contract: per-cluster choice between triangles and voxels by error is the Loubet split done with a production error metric; the stochastic normal pick is a microflake distribution sampled per pixel (noise traded for TAA); freezing animation at distance is a temporal discontinuity accepted for shadow cost. The CD Projekt Witcher 4 demo (June 2025, 60 fps on PS5 with ray tracing, per press) is the public showcase; no technical numbers on the far field were found.

---

## 6. Production pipelines (what is actually known)

| Product | What is documented | Lesson |
|---|---|---|
| **Ghost of Tsushima** (Wohllaib, GDC 2021 "Procedural Grass in Ghost of Tsushima"; Rockenbeck, GDC 2021 "Blowing from the West", vorticle-based wind) | Blades generated on the GPU per tile, clumping from a procedural Voronoi; secondhand: far blades drawn wider and fewer ("twice as wide, half as many"), about 83,000 blades on screen in about 2.5 ms (UNVERIFIED, blog sources only, talk behind GDC Vault) | Width-for-count is Cook's area-preserving pruning. Wind from a global simulated field that every grass level reads |
| **Horizon Zero Dawn / Forbidden West** (van Muijden, GDC 2017, GPU placement; Sanders, GDC 2018, "Between Tech and Art: The Vegetation of Horizon Zero Dawn"; McLaren, GDC 2022, deferred texturing for foliage) | Rule-based GPU placement from density maps, stable under refinement; HFW shades foliage and alpha-tested geometry through a loosely tiled deferred texturing system. No primary source found on HFW's far-vegetation LOD or impostors | Shading cost of alpha-tested foliage is its own budget line; placement stability is the precondition for LOD consistency |
| **MSFS 2020/2024** (Asobo) | Procedural vegetation over about 30 biomes; press claims "3 trillion trees" for 2024 (PC Gamer). No primary technical source on tree LOD. Users report trees 40 to 80 m away looking low LOD in VR since SU3 (forum) | The visible failure in planet-scale products is appearance popping and LOD aggressiveness, not geometry (also research 02, risk 1) |
| **Unreal Engine 5.7** | Nanite Foliage, above; Procedural Vegetation Editor outputs Nanite skeletal assemblies | Closest shipping analogue to S12, including its accepted compromises |
| **Bruneton and Neyret 2012** (CGF 31(2):373-382, "Real-time Realistic Rendering and Lighting of Forests") | Two representations with a seamless transition: z-fields (light fields plus height fields) for near trees, and a **shader-map**: a view-, light- and location-dependent shader on the terrain that accounts for cumulated sub-pixel effects; part of Proland (more than 100,000 instances). Whether it models the hotspot explicitly: UNVERIFIED (full text not re-read) | The only real-time precedent for "forest as a view- and light-dependent terrain material consistent with the instanced trees". Read the full paper before S12 designs its far level |
| **Perbet and Cani 2001** (I3D, "Animating Prairies in Real-Time") | Three grass levels (3D geometry, volumetric textures, 2D textures), smooth transitions computed on the fly by camera motion without stopping the animation; wind as procedural primitives (breeze, gusts, whirlwinds) shared by all levels | Wind consistency across LOD was solved in 2001 by making all levels read one wind field |

---

## 7. Remote sensing: canopy models are prefilters with 40 years of validation

Remote sensing has had to predict a pixel's reflectance from canopy structure since the 1970s, and validated it against goniometers, aircraft and satellites. These models are exactly the far-field levels we need, and their parameters are what our generators already know.

- **Turbid layer, SAIL family.** SAIL (Verhoef 1984, RSE 16:125-141): a horizontally homogeneous layer of small leaves with a leaf angle distribution; four-stream closed form. **SAILH** adds the hotspot through a correlation between incoming and outgoing paths parameterized by leaf size over canopy height, s_L = l / h (Kuusk 1985, 1991; UNVERIFIED in the primary source today, consistent across secondary descriptions). **4SAIL** (Verhoef, Jia, Xiao, Su 2007, IEEE TGRS 45(6):1808) is the robust modern form; **PROSAIL** couples it to the PROSPECT leaf model (Jacquemoud and Baret 1990; review Jacquemoud et al. 2009, RSE 113:S56). Meadows and alpine turf are SAIL canopies. Inputs: LAI, leaf angle distribution, s_L, leaf reflectance and transmittance, soil BRDF. All known to `grass` and `ecology`.
- **Discrete crowns, geometric optics and GORT.** Li and Strahler (1992, IEEE TGRS 30(2):276-292): crowns as spheroids on sticks, reflectance from four components (sunlit and shaded crown, sunlit and shaded ground) with mutual shadowing and the hotspot from overlap of view and sun shadows. **GORT** (Li, Strahler, Woodcock 1995, IEEE TGRS 33(2):466-480; analytic form Ni, Li, Woodcock, Caetano, Strahler 1999, IEEE TGRS 37(2):987-999) fills each crown with a turbid medium: between-crown gaps from geometry, within-crown gaps from Beer's law with the crown's leaf area density. That is precisely our per-tree far level (section 9.1): **a GORT crown is a rendering primitive.** The MODIS LiSparse kernel is a linearized Li-Strahler model (Wanner, Li, Strahler 1995, JGR 100(D10)).
- **Hotspot data.** Bréon et al. 2002 (above): half-widths 1 to 2 degrees typical, 1 to 5 over forest; amplitude 0.10 to 0.20 at 865 nm, 0.03 to 0.18 at 670 nm; width independent of wavelength; follows phase angle. Maignan, Bréon, Lacaze 2004 (RSE 90:210-220): over a large POLDER set, a hotspot-modified Ross-Li (Ross-Li-Maignan) with no extra free parameter fit best. The modification multiplies the volume kernel by (1 + 1 / (1 + xi / xi_0)), xi the phase angle, xi_0 = 1.5 degrees (form and constant from memory: UNVERIFIED, check the paper before coding). Still linear in the three coefficients, so ecology's pyramid exactness survives.
- **Clumping.** Chen et al. 2005 (RSE 97:447) mapped clumping globally from POLDER multi-angle data; conifer stands commonly 0.5 to 0.8 (UNVERIFIED range, also flagged in lighting-gi). Shoot-level clumping in conifers: spherically averaged shoot silhouette to total needle area ratio (STAR) and shoot recollision probability p_shoot, linearly related (Smolander and Stenberg 2003). **The conifer shoot is the natural first aggregate element**: canopy models for conifers treat the shoot, not the needle, as the scattering element.
- **Reference method.** RAMI (RAdiation transfer Model Intercomparison; Widlowski et al. 2007, JGR, RAMI-3) found 3D Monte Carlo ray tracers consistent enough to define a reference for every test case, and built the RAMI Online Model Checker on it; RAMI-IV moved to realistic "actual canopy" scenes with ensemble references; RAMI-V (2025) keeps those and adds two. Tools: DART (Gastellu-Etchegorry et al.), LESS (Qi et al. 2019, RSE 221:695), librat, Raytran. **This is the verification design we need for far bands, already worked out:** explicit 3D scenes, in-silico BRF over a direction grid, compared statistic by statistic. Our Mitsuba 3 reference (ARCHITECTURE section 6b) can be validated on a RAMI scene before it judges our LODs.

**Where remote sensing does not help:** it predicts pixel means, not texture inside the pixel; it ignores motion; and satellite products are biased by today's land use (ecology spec). So it supplies the far levels and the verification method, not the near levels.

---

## 8. Animated masses: prefiltering wind

Facts:
- Conifer fundamental sway frequencies are typically a few tenths of a hertz for 10 to 20 m trees (Moore and Maguire 2004, Trees 18:195, review; exact range UNVERIFIED). Grass and crops sway at roughly 1 to 3 Hz and organize into travelling waves, honami, through a lock-in between canopy oscillation and mixing-layer vortices (Py, de Langre, Moulia 2006, J. Fluid Mech. 568:425; de Langre 2008, Annu. Rev. Fluid Mech. 40:141; Finnigan 1979). Wavelengths and speeds: UNVERIFIED, to be measured from video for S13.
- At 100 FPS, the temporal Nyquist limit is 50 Hz, far above sway, so the problem is spatial: moving sub-pixel elements alias into shimmer.

Principle (proposed, SPECULATIVE in its general form, precedent in Perbet and Cani 2001 and Ghost of Tsushima):

1. **One wind function, band-limited by footprint.** `wind` publishes a pure function of (position, time) whose octaves are cut by the caller's footprint exactly as cloud and terrain noise octaves are (clouds Decision 2, procgen fbm morph). Every level of every mass reads it at its own footprint. The near level sees gusts and flutter; the far level sees only the gust field.
2. **Far levels express wind as orientation, not displacement.** Spatially averaging a bending field over a footprint leaves the mean bend and its variance. For SGGX the mean bend is a rotation of S and the variance a widening; for a SAIL layer it is a tilt of the leaf angle distribution; for crowns a lean of the ellipsoid. That is what makes honami visible from a kilometre: shading modulation of the orientation distribution, not motion of blades.
3. **Displacement may stop only when it is invisible.** Freezing animation (as UE does at small screen size) is allowed when the projected displacement amplitude is under 0.25 px and the orientation response is carried by the aggregate. Otherwise freezing is a temporal pop.
4. **Shadows follow the same rule.** Cast shadows of moving sub-pixel elements shimmer in cascades; below `light.resolved_scale` the statistical term (T, J with the current tilt) replaces them, as lighting-gi Decision 4 already requires for static geometry.

---

## 9. Recommended method per mass type

Distances below are where each level is expected to switch, from the pixel table in section 1 (switch when the finer level's smallest kept feature drops below about 2 to 4 px). The spikes measure the real switch points.

### 9.1 Conifer forest (S12)

| Level | Distance | Representation | Prefilter from the level below |
|---|---|---|---|
| F0 needles | to about 2 to 5 m | Explicit needles on S5 shoots | none (ground truth) |
| F1 shoots | about 5 to 140 m | Shoots as aggregate elements: a small SGGX or fibre-like microflake volume per shoot (or explicit shoot meshes with prefiltered opacity at the near end) with STAR, p_shoot and needle optics | Shoot silhouette and recollision computed from F0 by ray casting each generated shoot type (cheap, offline per shoot recipe) |
| F2 tree hybrid | about 35 m to 1.5 km | Loubet-style split: trunk and limbs larger than the footprint as cluster meshes (render-core); foliage as sparse voxels, voxel about 1 px, SGGX plus albedo plus a self-shadowing or non-exponential term; mip chain per tree | Voxelize F1 elements with occlusion preservation; self-shadowing statistics from F1 (Loubet and Neyret 2018); verify R, C, T, J against F1 |
| F3 GORT crown | about 1.5 to 6 km | One analytic primitive per tree: spheroid or cone of turbid medium (LAD, clumping, SGGX or G-function), ray-primitive intersection, optical depth = chord x LAD x G x Omega, sun transmittance through the same primitive for self-shadowing and cast shadows | Fit crown envelope, LAD and Omega so that the tree's directional C and T match F2 over the direction set |
| F4 stand material | beyond about 6 km (and below L_real use realized crowns) | `ecology` far-field material for the tree stratum, from the stand's crown size distribution, density, LAD, Omega, needle and ground optics: GORT (Ni et al. 1999) as the structural model, kernel coefficients (with structure-derived hotspot kernel) fitted to brute-force tile renders of F3 stands | Linear in area, so the pyramid is exact (ecology rule 6); bake from F3 tiles, not from satellites (ecology rule 5) |

Why not octahedral impostors at F3: (a) the sun moves (time slider, golden-path dates), and impostors carry no self-shadowing for arbitrary sun directions; (b) J (hotspot) needs camera and sun to see the same occluder, which an impostor shadowed by a proxy does not give; (c) per-instance variation from growth (S5) would need one atlas per variant; (d) the GORT crown is cheaper to evaluate (one quadric intersection) and is exactly the primitive the F4 model assumes, so F3 to F4 is consistent by construction. Impostors stay a measured fallback if F2 or F3 costs too much.

Transitions: per tree, chosen by `hash(ObjectKey) < blend(d)` so the same trees promote first from either direction (P6, P8 of ADR 0010); inside F2 the voxel mip morphs continuously. The F3/F4 handoff follows ecology rule 7 (stratum-set bakes, `band_blend`).

Lighting: F1 and F2 cast shadows through lighting-gi cascades only where the cascade resolves them (`light.resolved_scale`); below that, and always at F3 and F4, the level's own T and J provide shadowing for its own receivers (ground, understory). Forest-edge shadows at B1 (lighting-gi open question 3) are T of F4 projected along the sun, not heights added to the horizon map.

### 9.2 Meadow and alpine turf (S13)

| Level | Distance | Representation | Prefilter |
|---|---|---|---|
| M0 blades | to about 3 to 10 m (hero blade below 1 m: S8) | Explicit blades, GPU-generated per tile, S8's surface function and fades | none |
| M1 pruned blades | about 3 to 70 m | Blades kept by `hash(blade key) < keep(d)`, survivors widened to preserve total projected area, colour contrast compensated (Cook et al. 2007); clumps from ecology's `ecology.clump` instances | Area and contrast factors computed analytically from the kept fraction; verify C(omega) and block contrast against M0 |
| M2 canopy layer | about 70 m to 1 km | Terrain-attached layer of height h (0.1 to 0.5 m): SAIL-type closed form (4SAIL with Kuusk hotspot) or a LUT over (sun, view, relative azimuth) per meadow state; leaf angle distribution tilted by the band-limited wind; tussock-scale density variation from realized clump pages; parallax only while h is above a pixel (to about 300 m) | LAI, leaf angle distribution and s_L from M1 statistics; verify R, C, T, J against M1 tiles |
| M3 material | beyond about 1 km | Ecology's linear kernels baked from M2 plus ground | Linear |

### 9.3 Shrubland (sagebrush steppe, Gambel oak)

Same as forest at a smaller scale: explicit or voxel shrubs to about 234 m, GORT crowns (spheroids with LAD, silvery hairy leaves of high backscatter) to about 935 m, material beyond. **No spike covers this, yet sagebrush is most of what is under the camera on the descent into the valley** (ecology: valley 0.20 to 0.45 albedo vs forest 0.05 to 0.15). Recommendation: when S12's F3 primitive works, run it on sagebrush before a shrub spike is written.

### 9.4 Gravel, scree, soil, terrain detail (S10, `terrain-micro`, `soil`, `terrain`)

| Level | Representation | Prefilter |
|---|---|---|
| G0 clasts | Explicit clasts (SDF or mesh) keyed by ObjectKey while at least 2 to 4 px (1 cm pebble to 2.3 m, 10 cm cobble to 23 m, 1 m boulder to 234 m), per size class | none |
| G1 granular surface | Ground surface whose NDF and masking-shadowing include all clasts below the pixel: slope covariance from the measured size distribution and packing (LEAN/LEADR moments), mean albedo as exposed (weighted by visible area, not by volume), Smith masking-shadowing for the current light, a shadow-hiding opposition lobe whose width follows clast spacing over clast size (Hapke) | Moments add over size classes; exposure fractions from the same placement S10 uses for G0 |
| G2 terrain material | Terrain shading with the total omitted slope variance (terrain octaves plus clasts) | S7's missing term; LEAN from the amplitude table and the size distribution |

Volumetric granular rendering (Meng et al. 2015, SIGGRAPH: over 12x faster high-order scattering than explicit grains, 50 vs 628 hours; Müller et al. 2016) matters for translucent grains (sand, snow), not opaque rock. Gravel is a **surface** mass.

### 9.5 Snow (`snow-ice`)

Grains (0.1 to 1 mm) are sub-pixel beyond about 0.5 m, so snow is an aggregate at every distance except for glints.
- Volume optics: asymptotic radiative transfer (Kokhanovsky and Zege 2004, Appl. Opt. 43:1589; Warren 1982, Rev. Geophys. 20:67) for albedo and BRDF as functions of grain size and impurity, with subsurface diffusion near the camera.
- Glints: stochastic microfacet glints keyed by integer lattice (Jakob et al. 2014; Zirr and Kaplanyan 2016; Chermain et al. 2020; Deliot and Belcour 2023, binomial laws on anisotropic grids, real-time). Prefiltering rule: as the footprint grows, glint count per pixel grows and glints converge to the specular lobe with the same energy (that is the glint papers' own filtering argument).
- Surface relief (sastrugi, sun cups, 0.1 to 1 m): LEAN like terrain.
- Under and on forest: visible snow under trees is J (sunlit) and 1 - C (shaded) of the canopy level, not one gap number (ecology's `s_vis` uses view gap only). Intercepted snow on crowns changes the element albedo: possible without rebake only if bakes separate structure from optics (section 2).

### 9.6 Clouds (`clouds`)

The clouds spec already has the right architecture (one density function, octaves cut by footprint). Missing: dropping an octave of density removes variance, and transmittance of the mean density is lower than the mean transmittance (Jensen's inequality). Coarse levels then get too opaque and too bright on top. Corrections, in order of cost: scale extinction of coarse levels by an effective-thickness factor from the dropped octaves' variance (Cahalan et al. 1994: chi about 0.7 at fractal parameter 0.5, albedo within 3% of the true mean); or non-exponential transmittance (Vicini 2021). S9's "3D coverage noise inflates column cloud fraction by +0.42" is the same family of error. `clouds.lod_reflectance_delta` (3% mean, 8% p95) should get a twin for transmittance (cloud shadows on the ground).

---

## 10. Does one contract fit all masses?

No, if the contract is a list of statistics. Gravel has no transmission; a forest's defining statistic is directional gap fraction; a cloud's is optical depth distribution; snow's visible feature at close range is glints that aggregate into a lobe. Forcing one list either over-constrains surfaces (asking gravel for T) or under-constrains canopies (asking forests only for albedo and NDF).

Yes, if the contract is a form: every level preserves the rendered response of its footprint to light, measured the same way, plus the transitions and determinism rules. That is ADR 0010's structure: a common core and three statistic sets.

| Set | Masses | Must preserve (beyond the core) |
|---|---|---|
| Surface | terrain detail, soil, gravel, scree, rock faces, snow surface, bark, leaf and blade surfaces | NDF moments, masking-shadowing consistent with the light, opposition lobe for particulate surfaces, mean exposed albedo |
| Porous | forest, shrubland, meadow, litter layers, any canopy | C(view), T(sun), J(sun, view) (hotspot amplitude and width), clumping, element phase function (leaf angle distribution), multiple scattering (recollision), back-lit transmission |
| Medium | clouds, fog, snow interior, cell interiors (B6) | Transmittance (not density) per direction, phase function, single-scattering albedo, effective optical depth after octave removal |

Two counter-arguments, kept honest:
- *"Just make every mass porous and use one volume pipeline."* Surfaces as volumes bloat silhouettes and leak light (Vicini 2021), and cost more per pixel. Hybrid (Loubet 2017) exists because surfaces should stay surfaces.
- *"Perceptual metrics would catch all this without a contract."* No validated perceptual metric exists for landscapes (ARCHITECTURE section 9), and S7 showed a geometric pop gate passing (0.055 px) while shading pops were plainly visible. Physical statistics are measurable now; a perceptual gate can be added on top later.

---

## 11. Verification

**Brute-force references.**
1. *View reference (near bands, up to about 1 km).* Same camera, finest level everywhere, 64 to 256 jittered samples per pixel over the pixel footprint, HistoryFree lighting (lighting-gi). Feasible in the engine's slow mode or in Mitsuba 3.
2. *Tile reference (far bands).* A periodic tile of the mass (for a forest 100 x 100 m of F0 or F1 stand on its ground; for a meadow 5 x 5 m of M0) rendered with parallel rays as an in-silico goniometer. Direction set (minimum): sun zenith 20, 40, 60, 75 degrees; view zenith 0, 30, 60, 75, 85; relative azimuth 0, 90, 180; plus a ring at 0.5 degree steps out to 10 degrees around the exact hotspot. Outputs per direction pair: R, C, T, J. Compare each LOD's tile rendered the same way. Validate the reference renderer once on a RAMI-IV scene against the RAMI reference.

**Measurements per handoff (S7 method extended).**
- `pop_luma`: render each bench frame with this and last frame's LOD selection, same camera; fraction of pixels with change above 2 levels (S7 gate 1e-4 at p99 over frames).
- `prefilter_step_luma`: mean luma change of the mass's pixels when switching level l to l+1 at the switch distance, 16 x 16 block means: at most 0.5 levels per handoff, cumulative at most 2 levels over the Dive (S7, lighting-gi).
- `prefilter_abs_err`: per level, R vs reference over the direction set: at most 3% mean, 8% worst direction (aligned with clouds and lighting-gi).
- `gap_fraction_err`: C and T per direction, at most 0.01 absolute or 5% relative, whichever is larger.
- `hotspot_err`: J at the hotspot within 10%, half-width within 25% (provisional; set after the first reference run).
- `contrast_ratio`: standard deviation of block luma at the next coarser footprint, level l vs reference, within 0.9 to 1.1 (Cook's contrast compensation is what this catches).
- `shimmer_excess` (wind on, fixed camera, and on the golden path): frame-to-frame luma change minus that of a supersampled temporal reference; mean at most 0.5 levels, p95 at most 2 (S9 measured 0.13 to 0.24 mean, p95 at most 1.0 for clouds; S8 saw up to 25 from sub-pixel cell walls).
- `wind_spectrum_err`: power spectrum of block luma time series under wind, level l vs reference, per octave band within 20% (provisional).
- Determinism: dive and reverse dive frames identical (dive-grass-to-orbit), because LOD state and element subsets are pure functions of camera and integer keys.

Thresholds marked provisional are starting values; the first spike run sets them at about twice the measured reference noise, as lighting-gi does.

**Observers.** S12 and S13 say "both observers"; the term is not defined in the repo (camera and human eye, presumably, from `camera-optics`, not yet specced). This note adds a third that matters more for prefiltering: **the sun**. Every level is seen by the camera and by the sun, and they must see consistent occluders, or J (hotspot) and self-shadowing break.

---

## 12. How this lands on existing specs

| Spec | Change suggested (decided only through ADR 0010 and the owners) |
|---|---|
| ADR 0002 point 4, ARCHITECTURE section 4 | Consistency is measured on rendered responses (R, C, T, J, temporal), not on input parameters; "mean albedo" and "coverage" become direction-dependent |
| `ecology` | Hotspot-corrected kernel (open question 9): Ross-Li-Maignan or a structure-width hotspot kernel; bakes from brute-force tiles of the finest affordable level; store structure (i0, p, gap functions) separately from optics; `s_vis` for snow uses J for sunlit snow; realized pages feed the F4 and M3 inputs |
| `lighting-gi` | Decision 4 already says "counted once"; add: a mass's own receivers take shadowing from the same level the camera sees (J consistency); forest-edge shadows at B1 from F4's T along the sun |
| `terrain`, S10 | LEAN/LEADR moments for omitted octaves and clasts; Smith masking-shadowing; opposition lobe for particulate ground |
| `clouds` | Effective extinction for dropped octaves; transmittance twin of `lod_reflectance_delta` |
| `wind` (unspecced) | Publish one band-limited (position, time) function with a footprint argument; mean bend and bend variance as outputs for aggregates |
| `grass`, `trees-conifer`, `shrubs` (unspecced) | Declare statistic set (porous), level chain, switch distances, and the R, C, T, J metrics |
| bench | Tile goniometer harness; the metrics in section 11 |

---

## 13. Open questions

1. Real-time cost of SGGX foliage voxels with a self-shadowing or non-exponential term on the 4070 SUPER: unmeasured. S12 measures.
2. Whether the F3 GORT crown holds up visually at 2 to 6 px (crown texture inside a few pixels) or needs a 2^3 to 4^3 voxel step: S12.
3. Hotspot width from structure: element size over layer depth, as in Kuusk's s_L, applied at crown scale (crown radius over stand height) and at shoot scale; which dominates at which distance needs the tile reference.
4. Honami wavelength and speed for Wasatch alpine grass: measure from video (evaluation only, `bench/references/`).
5. Spectral or RGB bakes: structure/optics separation (section 2) makes NIR free; ARCHITECTURE question 8 is still open.
6. Whether temporal reuse (TAA, upscaler) may be relied on to converge stochastic choices (UE picks one normal per pixel per frame): ADR 0010 forbids a level whose single-frame, history-free render violates the abs-error gates by more than noise, so the golden frames stay valid.
7. Bruneton and Neyret 2012's shader-map and Loubet and Neyret 2017's numbers were not re-read today (access blocked); S12 should read both in full before designing F3 and F4.

## Sources

Graphics: Toksvig 2005 (JGT); Olano and Baker 2010 (I3D, LEAN); Dupuy et al. 2013 (SIGGRAPH Asia, LEADR); Han et al. 2007 (SIGGRAPH); Kaplanyan et al. 2016 (HPG); Bruneton and Neyret 2012 (TVCG survey); Heitz 2014 (JCGT 3(2)); Jakob et al. 2010 (SIGGRAPH, microflakes); Heitz et al. 2015 (SIGGRAPH, SGGX, https://research.nvidia.com/publication/2015-08_sggx-microflake-distribution); Zhao et al. 2016 (SIGGRAPH Asia); Loubet and Neyret 2017 (CGF 36(2):431, https://diglib.eg.org/handle/10.1111/cgf13138); Loubet and Neyret 2018 (CGF 37(2):111, https://diglib.eg.org/handle/10.1111/cgf13346); Heitz and Neyret 2012 (HPG); Vicini, Jakob, Kaplanyan 2021 (TOG 40(4), https://rgl.epfl.ch/publications/Vicini2021NonExponential); Bitterli et al. 2018 (SIGGRAPH Asia); Bako, Sen, Kaplanyan 2023 (TOG, https://arxiv.org/abs/2211.05932); Weier et al. 2023 (TOG 42(4), https://graphics.cg.uni-saarland.de/publications/weier-2023-neural-lod.html); Cook et al. 2007 (SIGGRAPH, https://graphics.pixar.com/library/StochasticSimplification); Wyman and McGuire 2017 (I3D, https://research.nvidia.com/labs/rtr/publication/wyman2017hashed); Enderton et al. 2010 (I3D); Décoret et al. 2003 (SIGGRAPH); Behrendt et al. 2005 (EG); Decaudin and Neyret 2009 (CGF); Neyret 1998 (TVCG); Karis et al. 2021 (SIGGRAPH Advances, Nanite); Epic Games, Nanite Foliage documentation, UE 5.7 (https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage, read 2026-12-10); Bruneton and Neyret 2012 (CGF 31(2):373, https://diglib.eg.org/handle/10.1111/v31i2pp373-382); Perbet and Cani 2001 (I3D, https://hal.archives-ouvertes.fr/inria-00537502); Meng et al. 2015 (SIGGRAPH, https://cs.dartmouth.edu/~wjarosz/publications/meng15granular.html); Müller et al. 2016 (SIGGRAPH Asia); Jakob et al. 2014 (SIGGRAPH); Zirr and Kaplanyan 2016 (I3D); Chermain et al. 2020 (PG); Deliot and Belcour 2023 (HPG/CGF).

Production: Wohllaib 2021 (GDC, https://gdcvault.com/play/1027214/); Rockenbeck 2021 (GDC, https://gdcvault.com/play/1027350/); van Muijden 2017 (GDC); Sanders 2018 (GDC); McLaren 2022 (GDC, https://www.guerrilla-games.com/read/adventures-with-deferred-texturing-in-horizon-forbidden-west); PC Gamer on MSFS 2024 trees (https://www.pcgamer.com/games/sim/microsoft-flight-simulator-2024-will-simulate-3-trillion-trees-and-is-borrowing-all-its-animals-from-planet-zoo); MSFS forum report on tree LOD (https://forums.flightsimulator.com/t/the-resolution-degradation-with-increasing-distance-of-3d-trees-is-far-too-aggressive-in-vr-since-su3/737783); Witcher 4 UE5 demo (https://www.pcgamer.com/hardware/the-witcher-4s-leafy-glory-is-all-down-to-epics-nanite-foliage-and-largely-so-is-the-fact-it-can-run-ray-traced-at-60-fps-on-a-lowly-ps5).

Remote sensing and physics: Nilson 1971; Ross 1981; Chen and Black 1992; Chen et al. 2005 (RSE 97:447); Verhoef 1984 (RSE 16:125); Kuusk 1985, 1991; Verhoef et al. 2007 (IEEE TGRS 45(6):1808); Jacquemoud and Baret 1990; Jacquemoud et al. 2009 (RSE 113:S56); Li and Strahler 1992 (IEEE TGRS 30(2):276); Li, Strahler, Woodcock 1995 (IEEE TGRS 33(2):466); Ni et al. 1999 (IEEE TGRS 37(2):987); Wanner, Li, Strahler 1995 (JGR 100(D10)); Lucht, Schaaf, Strahler 2000 (IEEE TGRS 38:977); Bréon et al. 2002 (JGR 107, doi:10.1029/2001JD001094); Maignan, Bréon, Lacaze 2004 (RSE 90:210); Knyazikhin et al. 1998 (JGR); Smolander and Stenberg 2003, 2005 (RSE); Huang et al. 2007 (RSE 106:106); Widlowski et al. 2007 (JGR, RAMI-3); RAMI benchmark (https://rami-benchmark.jrc.ec.europa.eu); Qi et al. 2019 (RSE 221:695, LESS); Hapke 1986 (Icarus 67:264), 2002 (Icarus 157:523); Warren 1982 (Rev. Geophys. 20:67); Kokhanovsky and Zege 2004 (Appl. Opt. 43:1589); Cahalan et al. 1994 (JAS 51:2434; NPG 1:156, https://npg.copernicus.org/articles/1/156/1994/); Oke 1987; Canham et al. 1990 (via lighting-gi); Moore and Maguire 2004 (Trees 18:195); Py, de Langre, Moulia 2006 (JFM 568:425); de Langre 2008 (Annu. Rev. Fluid Mech. 40:141); Finnigan 1979.
