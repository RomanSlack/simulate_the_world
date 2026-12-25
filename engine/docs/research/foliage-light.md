# Light in vegetation, from one leaf to a whole canopy

`scout-needles`, 2026-12-24. Code: `layers/materials/shaders/include/foliage.slang` (`fol_*`),
CPU twin `layers/materials/src/foliage.rs`, tests `layers/materials/tests/foliage.rs`, truth
`layers/materials/examples/foliage-truth.rs`, cost counter `layers/materials/tools/spirv_cost.py`.

**Status.** Fitted and tested against our own Monte Carlo. No engine image has been rendered with
it and no GPU time has been measured.

## Why foliage looks painted

Each plant shader adds its own guess for light that has met more than one leaf, and each guess
fades with depth more slowly than the light does. Shade then glows and crowns lose their depth.
Formulas copied by hand from the shaders and compared with the fitted model (not rendered;
base commit of 2026-12-24):

| Shader | Later orders of sunlight | Sky light |
|---|---|---|
| `leaves.slang` | 2.5 to 4.1 times too bright | 1.45 to 1.9 times |
| `shoots.slang` (conifer-near) | 1.7 to 10.9 times too bright, worst deep in the crown | 1.6 times at depth 0.2, 7.5 at depth 3 |
| `grass.slang` before gi's 320f53da | missing (0.017 to 0.022 red against 0.058 to 0.137 direct) | right at the tips, 20% low at the base |

## The model

Units: pi x radiance per unit normal sun irradiance (x `sun_w`) or per unit sky irradiance (x
`sky_w`). `x` is the cosine between the directions to the sun and to the eye. `r`, `t`: leaf
reflectance without gloss, and transmittance. `w = r + t`, `g = sqrt(1 - w)`.

1. **One leaf** (`fol_leaf`). Lambert on both faces, transmission through the far one, GGX wax lobe
   with Schlick's Fresnel (F0 0.04) on the lit face. The body is dimmed by what the lobe takes, so a
   white leaf returns 0.87 to 1.01 of the light at every angle tested. The measured reflectance
   table includes gloss: subtract `FOL_GLOSS` (0.02) first. Measured leaves fit a roughness of 0.078
   to 0.5 (Bousquet 2005, quoted by Habel 2007).
2. **Leaves too small to resolve** (`fol_phase`). Any convex Lambert body at random orientation has
   the Lambert sphere's phase function, so flat leaves and round needles share it:
   `2/3 (r A(x) + t A(-x))`, `A = (sin a + (pi - a) cos a) / pi`. Randomly turned mirrors scatter
   evenly but for Fresnel at the half angle (`fol_phase_gloss`). Upright blades blend toward a
   cylinder about the vertical (`fol_fibre_body`, `fol_lean`).
3. **Fibre gloss** (`fol_fibre_gloss`): the surface lobe of Marschner 2003, normalised as d'Eon 2011.
4. **Needle shoots** (`fol_clump*`). Light leaving a needle meets its own shoot again with
   probability `p` (Smolander and Stenberg 2003), so a shoot scatters `w (1 - p) / (1 - p w)`.
   `p = 1 - 4 STAR` by Cauchy's theorem; our traced shoots give 0.47 (spruce) and 0.35 (fir).
   First order carries the shoot's own hot spot.
5. **Between leaves** (`fol_fill_sun`, `fol_sky`). Two-stream solution by depth. Its sum over depth
   is exactly Hapke's closed form, which is `fol_canopy_sun`, so near and far agree by construction.
6. **Hot spot** (`fol_hot`, `fol_sun_seen`). A gap the eye looks through lets the sun in too: SAIL's
   overlap term (Verhoef 1998 after Kuusk 1991), set by `kappa` = leaf width x leaf area density.
7. **Round crowns** (`fol_crown_mu`): both cosines are softened by 0.85, because light also enters
   through the sides.

PROSPECT is not used. It predicts `r` and `t` from pigments, and the measured `optics` table already
supplies both.

## Error against the Monte Carlo

One thread, 36 s, full scale. Later orders are included and gloss is not. 30 sun and view pairs per
scene (sun zenith 20, 45, 70; view zenith 0 to 70). Percent, rms (bias):

| Scene, aspen leaf | sun 20 | sun 45 | sun 70 | sun behind | sun to the side | into the sun | worst |
|---|---|---|---|---|---|---|---|
| Broad leaves, kappa 0.2 | 2.6 (+1.6) | 2.9 (-0.7) | 3.3 (-2.2) | 3.2 (-1.0) | 2.3 (-1.2) | 2.9 (+1.0) | 6.7 |
| Small leaves, kappa 0.05 | 1.9 (+0.8) | 2.0 (+1.1) | 3.9 (-1.4) | 1.6 (+0.7) | 3.3 (+2.3) | 3.7 (-2.2) | 7.3 |
| Upright blades | 19.2 (+2.6) | 18.8 (+7.0) | 14.8 (+6.8) | 7.7 (-1.2) | 6.0 (-2.8) | 30.3 (+22.1) | 55.6 |
| Spruce shoots, p 0.46 | 11.4 (-9.5) | 10.5 (-8.4) | 10.8 (-7.0) | 12.1 (-9.0) | 10.7 (-9.7) | 8.6 (-6.3) | 17.5 |

"Sun behind", "to the side" and "into the sun" are view azimuths 0, 90 and 180 degrees from the sun.
Sky light: within 7.3% (leaves), 14.2% (blades), 11.6% (shoots). A leaf that scatters 90% has a sun
rms of 4.5 to 15.5% over the four scenes.

One round crown, sun phase angle 0 to 175 degrees:

| Optical radius | Mean over its leaves | Seen as one face |
|---|---|---|
| 1.2 | within 1.7% | up to 30% too dark |
| 2.4 | within 5.1% | up to 12.5% too dark |
| 5 | within 8% to 120 degrees, up to 26% above | within 5% to 120 degrees, +18% at 150, +68% at 175 |

One shoot, by phase angle: within 9% (spruce) and 6% (fir).

## Limits

- Upright blades seen from above against the sun are up to 56% too bright (view zenith 20 to 45).
  Near grass should use resolved blades with `fol_leaf`, not `fol_canopy_sun`.
- The hot spot of a shoot canopy is 6 to 10% too bright; elsewhere it is about 9% too dark.
- **Needles alone are darker than a real forest.** Closed canopy, sun zenith 35, seen from above,
  needle reflectance from the table: 0.015 / 0.019 / 0.007, against 0.026 / 0.025 / 0.015 measured
  from the air (`canopy_spruce_fir`). Aspen: 0.018 / 0.027 / 0.012 against 0.039 / 0.042 / 0.022. The
  missing light is reddish to neutral. Bark, litter and dead wood are the likely source, not proven.
  Do not brighten leaves to close this gap.
- Gloss x (1 - p) for shoots is reasoned, not traced. Gloss was checked by quadrature only.
- The shoot factor averages up to 8% above `fol_clump` for dark needles. At w = 1 it exceeds 1 by
  under 0.1% for r up to 0.6, and by about 1.4% for the extreme r 0.96, t 0.04.

## Cost

Scalar SPIR-V operations at -O2, not GPU time (`cost_none` is the empty baseline):

| Entry | add/mul | div | sqrt | exp, pow |
|---|---|---|---|---|
| `cost_none` | 12 | 0 | 0 | 0 |
| `cost_leaf` | 152 | 15 | 9 | 8 |
| `cost_needle` | 179 | 21 | 12 | 9 |
| `cost_canopy` | 182 | 17 | 12 | 0 |
| `leaves_fs` as it is / with the module | 223 / 279 | 2 / 15 | 1 / 8 | 2 / 9 |
| `shoots_fs` as it is / with the module | 411 / 604 | 3 / 22 | 1 / 9 | 1 / 9 |

`fol_fill_sun` and `fol_sky` vary slowly and can move to the vertex stage if this is too dear.

## Call sites

| Layer | Place | Use |
|---|---|---|
| trees-broadleaf | `leaves.slang`: `clear`, `soft` in `leaves_vs`; `direct`, `sky`, `inner` in `leaves_fs` | `fol_sun_seen`, `fol_leaf`, `fol_fill_sun`, `fol_sky` |
| trees-broadleaf | `broadleaf.slang` `canopy_fs` | `fol_canopy_sun`, `fol_canopy_sky` through `fol_crown_mu` |
| trees-conifer near | `shoots.slang`: `clear`, `soft`; the "already met needles" term | `fol_clump*`, `fol_fill_sun`, `fol_sky`, p 0.46 round or 0.35 flat |
| trees-conifer far | `stand.slang` `stand_fractions` (has the same phase function already) | add later orders with `fol_canopy_sun` |
| grass | `grass.slang` `leaf_shade`; `canopy_main` far away | `fol_leaf`, `fol_fibre_gloss`; `fol_canopy_*` with `fol_lean` |
| shrubs | `near.slang` (branch swarm/shrubs) `inner` | as `leaves.slang` |

Use one source of later orders per leaf. `foliage_gain` (lighting-gi) and `fol_fill_sun` plus
`fol_sky` describe the same light: with both, it is counted twice.

## What the engine showed (2026-12-25, lane foliage-light)

Built and rendered on a shared RTX 4090 pod, judged blind against photos. No layer has adopted the model yet.

| Layer | Against | Blind | Why it is not in |
|---|---|---|---|
| Broadleaf leaves (`swarm/foliage-light-leaves`) | tip 6d547165 | new: front, groves at noon and at low sun, backlit. Old: from below (by a hair), cloud shade (modestly) | crowns in cloud shade 20 to 25% darker, near silhouettes |
| Near oak brush (`swarm/foliage-light-shrubs`) | the same build with the old light | new: from 25 m and at eye level | a visible step to the far field, which is too pale and yellow |
| Grass (`swarm/foliage-light-grass3`) | gi's `foliage_gain` | 3 ties | the same picture, 1 to 9% apart |

- Cloud shade: lane cause-darktrees path traced the engine's crowns. They return too much sky light, not too little (0.108, traced 0.065). The sky light itself is 1.5 times too low there, and `leaves.slang` takes the shorter way out as a leaf's sky depth, so the inside is lit too evenly. Judge the leaves again with both corrected.
- `fol_shares` puts values of 4 and more in the alpha of `trees_broadleaf.surface`. A reader that takes `a - 1` compiles and is wrong: `ambient_share` (ADR 0115) did after a merge without conflict.
- One luminance share cannot hold a white glint. With the full hue difference between sun and sky shaded leaves turned navy, with half of it 0.65% of a near view did (0.34% with the old light).
- The band where `fol_fill_sun` went negative (fixed by audit-materials) was not the cause of the navy leaves: their share did not change with the fix.

## What would prove it wrong

- An engine crop of a sunlit crown whose ratio of shaded to lit foliage moves away from a photo's.
- A visible step where a layer fades from resolved leaves to the canopy form.
- A path-traced stand with bark and litter that still falls short of the measured canopies.

## Sources

Marschner et al. 2003; d'Eon et al. 2011; Smolander and Stenberg 2003; Knyazikhin et al. 1998;
Verhoef 1998 and Kuusk 1991, through the 4SAIL code in the R package ccrtm; Hapke's H function
(accuracy: arXiv 1010.4839, 1506.08089); Habel et al. 2007, quoting Bousquet et al. 2005. Read directly:
the ccrtm code and Habel. The others are cited from memory, search results or abstracts. Bousquet's own
paper could not be downloaded.
