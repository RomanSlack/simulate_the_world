# Clouds from orbit to the ground: how others do it, what reality looks like, what we change

clouds-0021, claude-agent-orbitclouds, 2026-12-12. Scope: the far field (B0 to B2, 10,000 km down to the hand-off to the near volumetric clouds) and the guarantee that every altitude shows one cloud field. Owner request 2026-12-12: the orbit clouds "look like shit"; the field must be one consistent field from space to the ground.

## 1. What the leading systems do

Source quality matters here. Most "orbit to ground" cloud systems in games have no primary technical publication; for those, only what can be checked is stated.

| System | Representation | Orbit to ground? | Source quality |
|---|---|---|---|
| Guerrilla, Nubis (Horizon Zero Dawn, 2015; Decima, 2017) | 2D weather map (coverage, type, precipitation) + 3D Perlin-Worley and Worley noise, ray marched in a shell; 1-in-16 temporal reprojection, about 2 ms on PS4 | No: ground and flight views to about 10 km altitude; far clouds are the same march with fewer octaves | Primary (SIGGRAPH Advances slides) |
| Nubis Evolved (2022) and Nubis Cubed (2023, Horizon Burning Shores) | Authored voxel clouds (density plus a signed distance field) stored compressed, plus noise detail at render time; distance-field stepping, fine steps in a thin shell at the cloud surface | Fly-through, not orbit | Primary (slides, no timings in the text versions) |
| Frostbite (Hillaire 2016) | Weather texture + 3D noise; energy-conserving step integration; Wrenninge multiple-scattering octaves; 2D cloud shadow texture; 1.6 ms at 1080p on Xbox One | Ground and air | Primary (PBS course notes) |
| Unreal Engine volumetric cloud | One ray marcher for every view, material-driven density (3D volume textures and whatever the material computes); "ground to outer space transitions" are a stated use case; beer shadow maps (cascaded) or ray-marched shadows; sample counts via `r.VolumetricCloud.ViewRaySampleMaxCount` and `DistanceToSampleMaxCount`; no cloud LOD system is described | Yes, by brute force: the same density, more samples | Primary (Epic documentation, read 2026-12-12) |
| Microsoft Flight Simulator 2020 / 2024 (Asobo) | Volumetric clouds driven by Meteoblue model data (about 250 million columns, Meteoblue partnership page); no technical talk on the renderer found | Flight altitudes only | Secondary only (forums, press). Not cited as fact |
| SpaceEngine | 2D cloud layers on planets; volumetric clouds announced or in development per forum and Steam posts | Orbit first | No technical source found |
| Star Citizen (StarEngine) | "Volumetric clouds at planetary scale", cloud shadows into the atmosphere, space-to-ground without loading screens, clouds placed from planetary data (CitizenCon 2954 coverage) | Yes, the closest analogue in games | Press and feature lists only; method unknown |
| Google Earth (historic weather layer), NASA Blue Marble | 2D satellite cloud images draped on the globe | Orbit only; nothing below | Not applicable (imagery as texture, which principle 3 forbids) |

What transfers:
1. **Everyone who goes from the ground to space uses one density function and one marcher** (UE, Star Citizen as described). That is our Decision 2 already. None of them publishes how the far field keeps its appearance when the density is band-limited. UE solves it by marching more samples; that does not solve the problem below (it is a prefiltering problem, not a sampling one).
2. **Nubis Cubed's lesson is about the near field:** step long in clear air, step fine in a thin shell at the cloud surface. We already do that (clouds-0012, clouds-0011).
3. **Nobody publishes a far-field LOD that preserves reflectance.** This is open ground, and it is exactly what fails in our orbit views (section 3).

## 2. What real cloud fields look like from orbit

### What each altitude resolves

With fov 50 deg and 1080 rows, a nadir pixel is about `H x 0.81 mrad`; our march runs at half resolution, so cloud texels are twice that.

| Camera height | Render pixel | Cloud march texel | Resolved cloud structure | Unresolved, so it must come out as the right mean brightness |
|---|---|---|---|---|
| 10,000 km (whole disc) | 8 km | 16 km | cyclones, fronts, ITCZ, stratocumulus decks, cell organisation (10 to 50 km) | cumulus fields, streets, small cells |
| 3,000 km | 2.4 km | 5 km | mesoscale cells, anvils, cloud streets of large wavelength | cumulus |
| 1,000 km | 0.8 km | 1.6 km | streets, open and closed cells, large cumulus congestus | fair-weather cumulus (0.1 to 1 km) |
| 300 km | 240 m | 490 m | individual cumulus over 0.5 km, their shadows | small cumulus, edge fractal detail |
| 60 km | 50 m | 100 m | cumulus shapes and their shadows, cauliflower tops of big towers | edge detail below 100 m |
| 10 km and below | under 10 m | under 20 m | everything | nothing (the near-field shapes, clouds-0012 to 0019) |

### Measured statistics (what the scorecard should reproduce)

| Property | Value | Source |
|---|---|---|
| Cloud perimeter fractal dimension | D = 1.35 +- 0.05 for areas 1 to 1.2 x 10^6 km^2 (satellite and radar, area-perimeter relation) | Lovejoy 1982, Science 216 |
| Cloud size distribution | power law, n(l) ~ l^-1.66, from about 0.1 km to over 1,000 km (MODIS and others) | Wood and Field 2011, J. Climate 24 |
| Shallow cumulus sizes | n(l) ~ l^-1.7 up to a break at 0.4 to 1.25 km (cloud-resolving simulations); Landsat cumulus fields show a break near 0.5 km diameter | Neggers et al. 2003, J. Atmos. Sci. 60; Cahalan and Joseph 1989, Mon. Wea. Rev. 117 |
| Reflectance power spectrum | about k^-5/3 over 0.2 to hundreds of km, with a "Landsat scale break" at about 200 to 400 m in stratocumulus, below which reflectance is smoother than the water (radiative smoothing: photons diffuse sideways about one transport mean free path) | Davis et al. 1997, J. Atmos. Sci. 54; Marshak et al. 1995 |
| Consequence for edges | from 300 km and above, cloud edges are sharp at the pixel (a 1 to 2 pixel transition), because the field is binary at about 100 m and the edge is fractal at every larger scale; soft edges a few km wide do not occur | from the two rows above |
| Optical depth inside clouds | broad, roughly gamma-distributed within a scene (Landsat marine boundary-layer clouds); MODIS liquid clouds mostly tau 2 to 30 | Barker, Wielicki and Parker 1996, J. Atmos. Sci. 53; MODIS MOD06 |
| Inhomogeneity | a broken or variable cloud reflects like a uniform one with about 0.7 of its mean optical depth (reduction factor chi about 0.7) | Cahalan et al. 1994, J. Atmos. Sci. 51; Oreopoulos and Cahalan 2005, J. Climate 18 |
| Mesoscale cellular convection (stratocumulus) | open and closed cells about 10 to 50 km across over subtropical oceans; closed cells bright with dark rims, open cells dark with bright rims | Wood and Hartmann 2006, J. Climate 19 (approximate range, check before using as a target) |
| Cloud streets | spacing about 2 to 4 times the boundary-layer depth (2 to 8 km), along the mean wind, tens to hundreds of km long | Etling and Brown 1993, Bound.-Layer Meteor. 65 |
| Anvils | tens to hundreds of km (mesoscale convective systems' cold shields over 100,000 km^2); flat, smooth, very bright tops with overshooting domes | standard (Maddox 1980 MCC criteria) |
| Global cloud fraction | about 67% (land 55%, ocean 72%) | King et al. 2013, IEEE TGRS 51 |
| Brightness distribution over land (visible) | strongly bimodal: clear land reflectance 0.1 to 0.3, thick cloud 0.5 to 0.9; intermediate values only at edges, thin cirrus and sub-pixel cumulus | GOES ABI and MODIS imagery (scorecard references below) |
| Cloud shadows on the ground | offset d = h tan(theta_sun): a 3 km base at sun zenith 60 deg casts its shadow 5.2 km away; from orbit, shadows are what make cumulus fields look 3D | geometry |
| Sun glint | the ocean's specular spot (tens to hundreds of km) shows through breaks in the cloud; clouds themselves have no glint | geometry; visible in every afternoon GOES-West image |
| Limb | slant paths through the cloud layer are 20 to 80 times the vertical; near the limb, broken fields merge into a continuous bright band and the gaps disappear | geometry (2 sqrt(2 R h)) |

### References used for evaluation (never engine inputs, outside git)

`$STW_DATA/refs/clouds/orbit/` (`layers/clouds/tools/orbit/fetch_refs.sh`, NASA GIBS, anonymous):
- MODIS Terra true colour, 7-2-1 false colour, cloud optical thickness and cloud-top pressure for 2012-06-25 (the June snapshot day; Terra crosses Utah near 17:55 UTC, the T18 snapshot hour), boxes over the Wasatch and the NE Pacific.
- GOES-West ABI GeoColor and band 2 (0.64 um) at **2026-10-01 22:30 UTC, the Dive instant**, and 2026-10-02 01:00 UTC (the audit's sunset), over the Wasatch and a Colorado box. GIBS keeps a rolling GOES archive of a few months, so these were fetched before they expire.
- ERA5 for the Dive instant exists (ARCO-ERA5 has 2026-10-01T22): `era5-2026-10-01T22` and `T23` are built (clouds-0021). ERA5 at T22 and GOES at 22:30 agree on the large structure over the Dive box: thin cirrus to the north-west, cloud over Colorado, clear Great Basin. ERA5 misses the scattered small cumulus GOES shows over the Wasatch and Uinta (sub-grid convection).

## 3. Why our orbit clouds look wrong (diagnosis from the code)

1. **Mean extinction instead of mean appearance (the veil).** Above a footprint of about 1 km, `cl_coverage` returns the probability that a point is cloudy, given the resolved coverage octaves, and the density is that probability times the in-cloud extinction. That keeps the mean extinction of the field (the calibrated cover), but appearance is not linear in extinction. A pixel half covered by tau-20 cloud is, in reality, half bright cloud (two-stream R = 0.77) and half ground seen clearly. The engine makes it a uniform tau-10 slab: R about 0.6 everywhere, transmittance e^-10, so the ground vanishes under a mid-grey sheet. This is the "low-contrast smeared veil" from 1,100 to 300 km. It also breaks scale consistency (rule 4) in what the eye sees: descending, the same area turns from a grey sheet into bright clouds with clear gaps.
2. **Soft probability edges.** Where an octave is unresolved, the cover transition is the CDF of the unresolved octaves' sum: several km wide at 1,000 km. Real edges are 1 to 2 pixels at every altitude (Lovejoy's fractal perimeters plus the binary field at 100 m).
3. **A spectral gap between 28 km and 8 km.** The snapshot is bilinear on a 28 km grid; the largest coverage octave is 8 km. A cell with ERA5 cover 0.4 becomes uniformly scattered 8 km blobs, with no organisation into the 10 to 50 km cells, streets and cloud masses seen in every satellite image. Below 60 km those blobs are the "flat soft grey blobs".
4. **Sun transmittance at coarse footprints looks only 6 km toward the sun** (2 samples, 2 and 4 km at footprints over 1 km). At low sun, a cloud is lit through 6 km of its own layer and nothing beyond, and the samples land in different clipmap levels (camera-centred squares) or in the direct density, so the lighting changes at level borders. A candidate for clouds-0014's rectangular stair-steps at sunset (to be confirmed by a render).

## 4. Plan (measured, one change at a time)

**Scorecard first** (`layers/clouds/tools/orbit/`): a nadir stack over one spot (3,000, 1,000, 300, 60 and 10 km, plus the ground) at the Dive instant with the matching ERA5 hour, fixed exposure, clouds on and off; every image box-averaged onto one ground grid (orthographic tangent plane at the spot), never finer than the reference pixel. Per view vs GOES or MODIS: cloud fraction and where it is (8 x 8 block correlation), cell sizes (median, cumulative slope, cells per area), the veil fraction (pixels brighter than ground but darker than cloud), cloud/clear contrast, edge width in km, spectrum slope. Across views: each view against the next finer one averaged onto its grid, so mean bias, mean absolute difference and mask IoU measure "the same field at every altitude".

**Step 1, appearance-preserving LOD (march only, no contract change).** Composite the cloudy fraction instead of diluting it: recover p (coverage) and the in-cloud extinction from the column the march already holds, march the in-cloud medium, and mix p x cloud + (1 - p) x what is behind (the independent column approximation, which is what satellite pixels are). Faded in between 250 m and 1 km footprint so the near field (Valley View, owner view) does not change. Expected: veil fraction and contrast move toward GOES; cross-scale bias toward 0.

**Step 2, organisation between the grid and 8 km (shared field definition, ADR).** Two candidates, to be weighed in the ADR:
- (a) *Stochastic:* coarse coverage octaves (64, 32, 16 km) with power-law amplitudes (Wood and Field), recalibrated per node so the cell cover still matches ERA5. Works for any date, including future and synthetic ones.
- (b) *Observed (lead's proposal):* downscale ERA5 cover with the satellite cloud mask at that instant (GOES-16/18/19 ABI clear-sky mask at 2 km every 5 to 10 min; MODIS at 1 km twice a day), so the field is what the satellite saw. This answers "if there is cloud from space, it is the same on the ground" literally. Costs and conflicts to weigh, stated now:
  - Decision 1 of the clouds README rejected satellite retrievals as *input* (swath gaps, hours between overpasses, contrails and ship tracks are present, closeness to "satellite imagery as texture", principle 3). A binary mask that only places ERA5's own cover is further from imagery-as-texture than a reflectance image, but it still carries human-made cloud (contrails are common in ABI masks over the US).
  - The scorecard compares the engine against the same satellite. If (b) is the input, "where the clouds are" is no longer a test. A held-out reference is then needed (input GOES-West, score against MODIS Terra or Aqua at its overpass, or GOES-East from another angle).
  - Coverage and time: GOES-16 entered service in 2017, so dates before 2017 (the June 2012 snapshot) have GOES-13/15 at 4 km IR and 1 km visible, ordered from NOAA CLASS (not anonymous). MODIS covers 2000 onward, twice a day. Since 2025 GOES-East is GOES-19, not GOES-16.
  - Night and twilight: a visible-band mask does not exist at night; the ABI mask uses IR then, which misses low cloud over cold ground.
  - Time evolution: a mask is one instant; the clouds-0016 agent's dynamics work advects the field, so an observed mask has to be advected with ERA5's wind between observations (GOES every 10 min makes that short).
  - Recommended form: (a) as the base field everywhere, with (b) as a *conditioning* of the coarse octaves where an observation within a tolerance exists (the observed mask sets the sign of the 16 to 64 km coverage noise, ERA5 still sets the cover per cell). Then the field degrades gracefully to (a) without data, and both are calibrated the same way.

**Step 3, lighting at coarse footprints.** Sun transmittance from the column optical depth along the sun (the README's B0 design, never built), consistent across clipmap levels; cloud tops past the terminator. Cloud shadows on the ground belong to clouds-0016.

**What would show we are wrong:** the scorecard's veil fraction and contrast do not move toward GOES after step 1 (then the veil is lighting or aerial perspective, not mixing); the cross-scale bias does not shrink (then the LOD is not the inconsistency); the near-field stills change (then the fade window is wrong).

## 5. Step 1 results (2026-12-12)

Measured on the scorecard (Dive target 40.65 N 111.80 W, 2012-06-25 18:00 UTC, MODIS Terra; numbers in `layers/clouds/README.md` Metrics and `experiments.jsonl`, images gallery 2150 to 2152):
- Mixing alone (independent columns) moved cloud fraction toward MODIS, but the clouds stayed grey. The second cause was lighting: from above, the octave lighting gives about 0.004 /sr at 150 deg scattering, while a tau-10 cloud reflects about R mu0 / pi, about 0.15 /sr. With the delta-Eddington slab source, the clouds are white from 3,000 km to 10 km.
- Contrast at 300 km went from 1.51 to 2.14 (MODIS 2.91) and the veil fraction from 0.69 to 0.40 (0.25). Block correlation with MODIS (where the clouds are) went from -0.40 / -0.16 / 0.08 to 0.59 / 0.34 / 0.45 at 3,000 / 1,000 / 300 km.
- The owner view is at noise level. The cost is within noise (Dive clouds p99 1.192 to 1.196 ms, L40S).
- Not solved, as section 3 predicted: organisation between the grid and 8 km (ADR 0040), and soft blob edges at 60 and 10 km.

## Sources

- Schneider and Vos 2015, Schneider 2017, 2022, 2023: SIGGRAPH Advances (URLs in `layers/clouds/README.md`).
- Hillaire 2016, Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite, SIGGRAPH PBS course.
- Epic Games, Volumetric Cloud Component (documentation): https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine
- Meteoblue and Microsoft Flight Simulator: https://business.meteoblue.com/articles/microsoft-flight-simulator-partnership-meteoblue
- Star Citizen cloud coverage (press, not technical): https://wccftech.com/star-citizen-gets-gorgeous-volumetric-clouds-but-squadron-42-is-still-mia/ ; https://scopique.github.io/scopique_blog/posts/2024/10/21/citizencon-2954-brave-new-worlds/
- Ford 2024, Real-Time Rendering of Atmospheric Clouds, MSc thesis, University of Washington (low-altitude only; no weather data, no LOD): https://digital.lib.washington.edu/researchworks/items/fdd6d0c2-e3fa-4914-9735-62177b690370
- Lovejoy 1982, Science 216, 185 to 187. Wood and Field 2011, J. Climate 24. Neggers, Jonker and Siebesma 2003, J. Atmos. Sci. 60. Cahalan and Joseph 1989, Mon. Wea. Rev. 117. Davis, Marshak, Cahalan and Wiscombe 1997, J. Atmos. Sci. 54. Marshak, Davis, Wiscombe and Titov 1995, Remote Sens. Environ. 52. Barker, Wielicki and Parker 1996, J. Atmos. Sci. 53. Cahalan et al. 1994, J. Atmos. Sci. 51. Oreopoulos and Cahalan 2005, J. Climate 18. Wood and Hartmann 2006, J. Climate 19. Etling and Brown 1993, Bound.-Layer Meteor. 65. King et al. 2013, IEEE TGRS 51. Maddox 1980, BAMS 61.
- Data: NASA GIBS (MODIS Terra MOD06 layers, corrected reflectance; GOES-West ABI GeoColor and band 2), ERA5 via ARCO-ERA5 (CC BY 4.0).
