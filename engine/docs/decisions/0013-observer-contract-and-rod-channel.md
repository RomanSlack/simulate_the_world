# ADR 0013: Observer contract: camera-optics owns exposure and the scored image, golden frames name their observer state, rods come from RGB until night scenes measure otherwise, and color.hdr alpha is reserved for a rod channel

**Status:** Accepted (2026-12-11, claude-lead under standing delegation). Rods stay an RGB estimate; `color.hdr` alpha is reserved for a future rod channel; the switch-on trigger is a night test path with RGB rod error above 0.1 log10.
**Date:** 2026-12-11
**Number note:** 0010 is taken, 0011 is in flight (lighting frame order), 0012 is the plant placement ADR written in the same branch as this one. If another branch also uses 0013, the later merge renumbers.
**Affects:** `camera-optics` (owner), `render-core` (`color.hdr`, `frame.uniforms`, TAAU), `bench` (scored image, path files, scorecards), and every writer of `color.hdr` or of a radiance buffer: `atmosphere`, `celestial`, `clouds`, `lighting-gi`, `materials`, `ecology` (far-field bakes), `water-lakes`, `ocean`. Task `camera-optics-0002`.

## Context

`camera-optics` (spec and first slice, 2026-12-10) turns one radiometric scene image into what a camera, an eye or a microscope records. Four things in it cross layer boundaries and need one decision: who sets `pre_exposure`, which image the bench scores, how a golden frame pins a time-varying observer, and whether the pipeline carries a fourth spectral channel for rods.

### The rod question, with the numbers

Rods respond to V'(lambda) (peak 507 nm), which is not a combination of the CIE 1931 functions, so the scotopic signal is not exactly derivable from linear Rec.709 radiance. The spec measured the best linear estimate (`SCOTOPIC_FROM_REC709`) at 0.4 to 8.4% error over 27 broadband spectra but **30% to 29x** over isolated 20 nm Gaussians, and argued that "the natural night sky is mostly airglow lines". The lead's summary also cites the 12.1 min rod-cone break. That number is a property of the adaptation model (`EyeState`), not of the spectral channel: a 12% error in rod luminance moves the adaptation level by 0.05 log10 units, about 0.2 min at the model's 0.24 log10/min rod recovery slope.

The premise needed a real night-sky spectrum. Patat 2008 (*A&A* 481: 575, six years of dark-time spectra at Cerro Paranal, zenith-corrected, Table 5) gives the share of V-band sky brightness per line: **[OI] 557.7 nm 20% on average (3% to 62%), Na I D 2% (under 1% to 8%), [OI] 630.0 nm 2% (under 1% to 12%)**, with 557.7 nm at 230 R on average (40 to 750 R) and 630.0 nm at 150 R (10 to 950 R). So lines are about a quarter of the V band on an average dark night, and the rest is broadband (airglow pseudo-continuum, zodiacal light, integrated starlight). Moonlit nights are broadband: moonlight is reflected sunlight (the Moon is in the broadband test set at 0.4 to 3.0% error), and the moonlit sky is Rayleigh-scattered moonlight.

New unit test `photometry::tests::airglow_rod_channel` (`layers/camera-optics/src/photometry.rs`) builds synthetic moonless skies: broadband in equal photopic thirds (5,778 K zodiacal stand-in, 4,500 K starlight, a pseudo-continuum flat in photons; shapes UNVERIFIED until `celestial` and `atmosphere` publish the real components), plus lines at 557.7, 589.3, 630.0 and 636.4 nm in Patat's average, 630-heavy and Na-heavy ratios, scaled to 3%, 24%, 50%, 82% and 100% of the photopic luminance. Each sky is seen directly and reflected by grey, leaf, soil and snow reflectances. Errors of the rod (scotopic) signal, relative:

| Rod signal from | Average night, lines 24% of V (9% of the rod signal) | Lines 50% of V, any ratio | Lines 82% of V, any ratio | Lines only |
|---|---|---|---|---|
| (a) RGB, fixed `SCOTOPIC_FROM_REC709` (today) | sky +3.8%, soil +3.7%, **leaf +12.1%** | up to 25% (leaf, average ratios), soil -15% (630-heavy) | up to 47% | up to 161% |
| (b) RGB, estimator refitted on night spectra | -5.4 to +2.5% | up to 26% on 630-heavy nights; **28.6% on daylight spectra** | up to 75% | up to 255% |
| (b2) RGB, estimator refitted every frame from that frame's sky spectrum | held-out leaf **+54%** (moon held out: 0.0%) | +72% | +117% | |
| (c) exact rod channel in `color.hdr` alpha, stored as f16 x `pre_exposure` | **0.04% worst over all cases** (direct light, emitters) | same | same | same |
| (c1) rod channel reflected by a material with **one** rod-band reflectance | leaf -6.7%, soil -2.0% | leaf -16% | leaf -32% | leaf -45% |
| (c2) rod channel reflected by a material with **two** rod reflectances (broadband, and at the airglow lines) mixed by the frame's line share of rod irradiance | 0.1% | **4.3% worst** | 12.5% (Na-heavy leaf) | 26% (Na-heavy leaf) |

What the table says:

1. The 30% to 29x figure belongs to isolated narrowband light, not to the night sky. On an average moonless night the existing RGB estimate is within **12.1%** (0.05 log10) at worst, against the 0.1 log10 unit (26%) tolerance of camera-optics' own psychophysics metric (`optics.psychophysics_err`).
2. RGB fails beyond that tolerance only on line-heavy nights: lines at 50% of V or more, the upper tail of Patat's distribution.
3. **A rod channel is not exact for reflected light unless materials know the illuminant.** With one rod-band reflectance per material, which is what "layers that compute spectra write it exactly, the rest write the estimate" implies, a leaf under the average night is still off by 6.7%. That is barely better than the 12.1% of RGB, at the cost of a contract on eight layers. The reason: under line light a surface's effective rod reflectance is its reflectance at 557.7 nm, not its V'-weighted mean. Only the two-term material (c2) reaches the task's 5% target, and only for lines up to 50% of V.
4. Cheap substitutes do not work. A night-fitted estimator breaks daylight and 630-heavy nights. A per-frame refit overfits its reflectance library: a held-out leaf is off by 43 to 117%.

### Cost of carrying a rod channel (1920 x 1080, 2,073,600 pixels, RTX 4070 SUPER at 504 GB/s)

| Option | Memory | Traffic per frame | GPU time | Other cost |
|---|---|---|---|---|
| Alpha of `color.hdr` (`Rgba16Float`, 16.6 MB) and of the TAAU history (16.6 MB) | **0 MB** (alpha exists and is unused) | 0 extra bytes for passes that write whole texels | ALU only: about 20 FLOP per pixel is 4 x 10^7 FLOP, microseconds | alpha can no longer be blend coverage; TAAU resolves 4 channels |
| Separate `R16Float` rod target plus its TAAU history | **+8.3 MB** (4.15 MB each) | about 37 MB: material resolve write 4.15, `atmosphere.composite` and clouds composite read-modify-write 8.3 each, TAAU 12.4, observer read 4.15 | **about 0.07 ms** at peak bandwidth, about 0.11 ms at 70% efficiency (1.1% of the frame) | one more binding per writer; identical physics to the alpha option |
| Rod band through light transport (needed for c2) | under 1 MB: `atmosphere.ap_volume` alpha is already mean transmittance, so a second 32^3 `Rgba16Float` volume (256 KB); sky SH9 from 27 to 36 coefficients; ecology far-field BRDF from 24 to 30 bytes per cell; alpha of the transmittance LUT and the `light.env` cube is free | negligible | under 0.01 ms | `atmosphere` adds a 507 nm (or V'-band) channel, `celestial` emits rod radiance, `lighting-gi` carries rod sky irradiance, `materials` and `ecology` carry two rod reflectances, `frame.uniforms` one line-share scalar |
| 4-wavelength pipeline (four point samples instead of RGB) | 0 MB for `color.hdr`; +33% in every RGB table and material parameter | +33% in non-RGBA buffers | ALU +33% in radiance math | point samples cannot represent lines that fall between them; photopic luminance stops being exact (today 2e-4); every radiance convention and test is rewritten |

The money cost is near zero either way. The real cost of the rod channel is a correctness contract across eight layers that only pays off on line-heavy moonless nights, which are not on The Dive's daylight path.

## Decision

1. **`pre_exposure` belongs to `camera-optics`.** It is `0.0625 x 683 / L_adapt` (L_adapt in cd/m^2: the camera's metered level or the eye's adaptation level), computed on the CPU and written into `render-core`'s `frame.uniforms` for the next frame. Every writer of `color.hdr` multiplies absolute radiance by it. This keeps the noon Sun disc at 1.5 x 10^4 (f16 maximum 65,504) and 10^-4 of the adaptation level at about 1% f16 precision (camera-optics spec).
2. **The scored image is `color.display`** (`Rgba8Unorm`, sRGB-encoded bytes written by storage write) of the **camera observer**. Photo-based realism metrics (ADR 0005) run only on it. The eye observer is judged by psychophysics conformance (`optics.psychophysics_err`, `optics.dark_adaptation_err`) and human studies, never against photographs.
3. **Every golden frame names its observer and observer state** in the bench path file: either a fixed state (`observer = { kind = "camera", f_number, shutter_s, iso }` or `{ kind = "eye", adapt_cd_m2, cone_limit, rod_limit }`) or `observer_replay_from = <frame>`, integrated at the path's fixed time step. The scorecard records the state used. No observer state may depend on wall clock or on frames outside the path.
4. **Rods come from RGB for now.** The rod signal is `SCOTOPIC_FROM_REC709 . rgb`, computed by `camera-optics` alone (as `optics.slang` does today). No other layer writes a rod value.
5. **`color.hdr` alpha is reserved for scotopic radiance** (V'-weighted spectral radiance in W m^-2 sr^-1, times `pre_exposure`; for daylight-like light it is about 0.98 of the Y radiance, so it has the same f16 range). Until point 6 switches it on: no pass may give it another meaning. In particular no pass may use it as blend coverage: translucent compositing into `color.hdr` uses compute read-modify-write (as `atmosphere.composite` already does) or dual-source blending. TAAU carries all four channels so that switching on needs no format or pass change. Writers may write 0.
6. **Switch-on rule.** The rod channel is turned on when `celestial`/`atmosphere` produce the night-sky spectrum (celestial open question 4) and a night golden path shows `optics.scotopic_rgb_err` above 0.1 log10 unit (26%) at the 95th percentile of sky and ground patches against a spectral reference. When it is turned on, it is turned on **whole**, never as the one-term version: emitters write exact rod radiance; `atmosphere` carries a rod band; `lighting-gi` carries rod sky irradiance; `materials` and `ecology` bakes carry two rod reflectances (broadband V'-weighted, and V'-weighted at the airglow lines); `frame.uniforms` carries the line share of rod sky irradiance. Target: 5% (`optics.scotopic_rgb_err` narrowband), measured at 4.3% worst for lines up to 50% of V.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| **Rod channel in alpha now, one-term materials** (the task's proposal) | Exact only for emitted light. Reflected light is still off by 6.7% (average night, leaf) to 45% (lines only), against 12.1% for doing nothing. It puts a contract on eight layers before any night scene exists |
| Rod channel in alpha now, full (two-term materials, rod light transport) | Meets 5% for lines up to 50% of V at under 1 MB and under 0.01 ms. But no layer can write it correctly before the night-sky spectrum exists (celestial open question 4 is unowned), and The Dive is a daylight path. Kept as the switch-on target (point 6) |
| Separate `R16Float` rod target | Same physics as the alpha option for +8.3 MB and about 0.07 to 0.11 ms per frame. Its only gain is keeping alpha free for coverage, and the frame design has no hardware-blended writer that needs it |
| Estimator refitted on night spectra (fixed) | 28.6% error on daylight spectra and 26% on 630-heavy nights. It would need a per-frame regime switch and still fails the 630-heavy case |
| Estimator refitted per frame from the sky spectrum ("derived scotopic estimate from a spectral basis") | Zero GPU cost, but it overfits its reflectance library: a held-out leaf is +43% even under almost broadband light (lines at 3% of V). Any three-term basis is a linear estimator, so it cannot beat the information limit of three numbers |
| 4-wavelength pipeline | Point samples miss lines between them, exact photopic luminance is lost, and every radiance convention is rewritten. A band-integrated fourth channel with V' as its band is exactly the rod channel above |
| Full spectral real-time | ARCHITECTURE open question 8; nothing in the observer requires it. Rods need one extra band, not a spectral renderer |

## Consequences

- `render-core`: document `color.hdr` alpha as reserved (point 5). TAAU resolves and clamps 4 channels (the rod channel clamped on its own, not in YCoCg). Never bind `color.hdr` as a blend target with alpha as the coverage factor.
- `bench`: path file schema gains `observer` and `observer_replay_from`; scorecards record the observer state; realism metrics read `color.display` of the camera observer. A night golden path (moonless, average airglow) is needed before point 6 can be evaluated.
- `camera-optics`: keeps the RGB rod estimate; `optics.scotopic_rgb_err` gains the night-sky rows from `airglow_rod_channel` (average night, lines 24% of V: 12.1% worst) next to the isolated narrowband rows, which overstate the night case. The `narrowband <= 5%` target applies only after switch-on.
- `celestial` / `atmosphere`: airglow ownership (celestial open question 4) now blocks two things: `celestial.night_sky_brightness_err`, and the evidence for or against the rod channel. Whoever owns airglow should publish its spectrum with line ratios from Patat 2008 or Leinert et al. 1998.
- `materials` and `ecology`: no change now. If point 6 triggers, two scalar rod reflectances per material and per far-field bake (from spectral libraries such as USGS splib07, which ecology already uses).
- Daylight is unaffected: rods are saturated above about 5 cd/m^2 (CIE 191 photopic range), so the rod error only matters in mesopic and scotopic frames.

## How we would know we were wrong

- A night golden frame shows `optics.scotopic_rgb_err` above 0.1 log10 at the 95th percentile with the measured night-sky spectrum. Then point 6 triggers (the decision anticipates this; it is wrong only if that happens on average nights, which would mean the line share is far above Patat's 24%).
- The psychophysics suite (task 0004) or a human study detects rod-signal errors below 12% (Purkinje shift, night colour), making the RGB tolerance too loose.
- A narrowband source enters the scope at scotopic or mesopic levels (bioluminescence, sodium-rich fire, aurora in a time-slider world): it breaks the RGB estimate locally whatever the sky does.
- A layer needs `color.hdr` alpha for something else (coverage of a hardware-blended pass, a TAAU reactive mask) and dual-source blending or compute compositing costs more than about 0.1 ms. That is the price of the separate `R16Float` target, and at that point the reservation is no longer free.
