# Layer: Camera and eye optics (`camera-optics`)

**Maturity:** M1 (Specced). First code slice in `src/` (crate `stw-camera-optics`): absolute exposure, a camera observer and an eye observer as render-core passes, demo pair in gallery 270 and 271.
**Bands:** all (B0 to B6)
**Depends on:** `render-core` (frame graph, `color.hdr`, `vis.depth`, `vis.motion`, `frame.uniforms`), `flight-camera` (FOV, focus distance, velocity), `celestial` (Sun and Moon direction, disc radiance and solid angle, for glare), `atmosphere` (nothing directly; its radiance arrives through `color.hdr`), `bench` (reference photos with EXIF, golden frames with a fixed observer state), `micro-plant` and `lighting-gi` (the B6 microscope's illumination, see Representation)
**Depended on by:** `bench` (every realism metric runs on the camera observer's output), `render-core` (`pre_exposure` for the next frame), `xr` (the VR eye model), every layer that writes `color.hdr` (the units contract, and the proposed rod channel)

## Purpose

Turns the scene, one image of absolute radiance, into the pixels a particular **observer** would record or see: a **camera** (what made the bench's reference photographs), a **human eye** looking at a display or through a VR headset, or a **microscope** in B6. It owns exposure and adaptation, the observer's spectral response (cones, rods, sensor), its optics (lens or eye point-spread function, depth of field, diffraction, vignetting, glare), its temporal behaviour (shutter, adaptation time constants, sensor noise), and the final mapping to the display's real luminance range. It is **not** responsible for light transport in the scene (`atmosphere`, `clouds`, `lighting-gi`, `materials` produce radiance), the camera's pose and motion (`flight-camera`), upscaling (`render-core` TAAU, which runs before this layer), or the specimen and illumination under the microscope (`micro-plant`, `lighting-gi`; see B6).

## The owner's question: camera, eye, or both?

**Both, plus a microscope, as interchangeable observers on one scene image.** The lead proposed this; it holds, with five corrections found while testing it:

1. **The shared image is radiometric, not cd/m^2.** The engine's contract (`atmosphere`, `celestial`, `render-core`) is radiance in W m^-2 sr^-1 per channel of linear Rec.709, from spectra through the CIE 1931 colour matching functions. Luminance is exact from that (`L = 683 * Y`, tested to 2e-4), and a single cd/m^2 number would throw colour away. So "absolute photometric units" means: radiometric RGB in absolute units, with luminance derivable exactly. What is *not* derivable is the rod signal (below).
2. **The eye needs a fourth spectral channel that RGB cannot supply.** Night vision is rods, whose sensitivity V'(lambda) peaks at 507 nm and is not a combination of X, Y, Z. Measured in this slice (`photometry::tests::scotopic_from_rgb_error`): the best linear estimate from Rec.709 RGB is within 0.4 to 8.4% for broadband natural spectra (blackbodies 1,800 to 25,000 K, Rayleigh sky, leaf, soil, Moon, snow under sun and sunset light), but off by 30% to 29x for narrowband light. **The natural night sky's largest component is airglow, which is line emission** (557.7 nm oxygen green, 589 nm sodium, 630 nm oxygen red; celestial open question 4). So the RGB pipeline fails for rods exactly where rods matter. Proposal (task 0002, needs an ADR): `color.hdr`'s unused alpha channel carries scotopic radiance (V'-weighted, times `pre_exposure`); layers that compute spectra write it, the rest write the RGB estimate. **Revised in [ADR 0013](../../docs/decisions/0013-observer-contract-and-rod-channel.md) (Proposed)** after measuring a realistic night sky (lines about 24% of V, Patat 2008): RGB stays, alpha is reserved, and the channel is switched on whole only if a night golden path needs it.
3. **The bench cannot judge the eye observer against photographs.** Photos are camera observations by definition. Realism metrics (ADR 0005) run on the camera observer only; the eye observer is judged by psychophysics conformance tests (threshold vs intensity, acuity, dark adaptation, mesopic photometry, glare) and by human studies. Mixing them would let the eye model be tuned to look like photos, which is the opposite of its purpose.
4. **The microscope is not a third post effect.** Below about 0.1 mm the unaided eye resolves nothing (1 arcmin at the 25 cm reading distance is 73 um, a third of an epidermal cell file), so in B6 "the eye" and "the camera" both look *through* a microscope. The microscope also changes the illumination (transmitted light from a condenser, or epi-illumination), which is a scene change owned by `lighting-gi` and `micro-plant`, not image processing. This layer owns only the instrument's optics: numerical aperture, point-spread function, depth of field, magnification.
5. **Glare cannot be computed from `color.hdr` alone at noon.** The Sun disc (about 1.6 x 10^9 cd/m^2 through the air) is 3 x 10^5 times a bright sky; `Rgba16Float` holds that only with a carefully placed `pre_exposure` (see Outputs), and a disc of 9 pixels does not sample the veiling glare correctly anyway. Sources brighter than the image's reliable range (Sun, Moon, Venus) are passed analytically from `celestial` as glare sources; the rest of the image is convolved.

What the lead got right and this spec keeps: one scene image; observers swap without touching scene layers; camera matched to each reference photo (exposure from EXIF, response, white balance, noise, lens MTF, vignetting); the eye with time-varying adaptation, mesopic and scotopic vision, glare and display-referred tone mapping; and fixed observer state per golden frame.

## What reality looks like

### Light levels the observer must span

| Scene | Value | Source |
|---|---|---|
| Sun disc, top of atmosphere | 1.97 x 10^9 cd/m^2 mean | celestial README (Darula et al. 2005) |
| Full Moon disc, top of atmosphere | about 4,900 cd/m^2 | celestial README |
| Ground illuminance, Sun at 0 deg / -6 / -12 / -18 deg | 759 / 3.41 / 0.0081 / 0.00065 lx | Schlyter, "Radiometry and photometry in astronomy" (stjarnhimlen.se/comp/radfaq.html) |
| Full Moon overhead; starlight plus airglow; starlight only | 0.267 lx; 0.002 lx; 0.0002 lx | same |
| Moonless natural night sky at the zenith | about 1.7 x 10^-4 cd/m^2 (22.0 mag/arcsec^2) | Leinert et al. 1998 via celestial README |
| Total range in one Dive (noon Sun disc to dark sky) | 1.2 x 10^13, 43 stops | arithmetic |
| Range inside one daylight frame (Sun in view vs shadowed ground at 500 cd/m^2) | about 3 x 10^6, 22 stops | arithmetic |

### The camera

| Quantity | Value | Source |
|---|---|---|
| Saturation-based exposure | sensor saturates at L_sat = 78 / (S q) x N^2 / t cd/m^2, q = 0.65 | ISO 12232; Lagarde and de Rousiers 2014, "Moving Frostbite to PBR", section 5.1 |
| Reflected-light meter | N^2 / t = L S / K, K = 12.5 (Canon, Nikon); puts the metered average at q K / 78 = 10.4% of saturation | ISO 2720; same |
| Sunny 16 | f/16, 1/100 s, ISO 100 = EV100 14.6 for a sunlit scene | standard; `exposure::tests::sunny_16` |
| Sensor spectral sensitivities | not colour matching functions (Luther condition fails); 28 cameras measured, a 2-dimensional principal subspace explains most of the variation | Jiang, Liu, Gu and Susstrunk 2013, WACV, pp. 168-179 |
| Camera response (JPEG) | manufacturer-specific tone curves; 201 measured response curves span a low-dimensional space (EMoR) | Grossberg and Nayar 2003/2004, "What is the space of camera response functions?" / "Modeling the space of camera response functions", IEEE TPAMI 26(10) |
| Sensor noise | Poisson photon noise plus Gaussian read noise, signal-dependent variance a x + b | Foi, Trimeche, Katkovnik and Egiazarian 2008, IEEE TIP 17(10):1737; characterisation standard EMVA 1288 |
| Natural vignetting | cos^4 of the off-axis angle (40 deg corner of a 45 deg vertical FOV: 0.34, 1.6 stops); real lenses add mechanical and pupil effects, partly corrected in JPEGs | standard radiometry |
| Diffraction | Airy disc diameter 2.44 lambda N_eff, N_eff = N (1 + m); 1:1 macro at f/16 at 550 nm: 43 um, 7 to 10 pixels of a modern sensor | standard optics |
| Macro depth of field | about 2 N c (1 + m) / m^2: 1:1, f/16, c = 10 um gives 0.64 mm | standard approximation |
| Lens flare, ghosts | real multi-element lenses do produce ghosts of the Sun along the optical axis; physically simulable | Hullin, Eisemann, Seidel and Lee 2011, ACM TOG 30(4):108 |

### The eye

| Quantity | Value | Source |
|---|---|---|
| Vision regimes | photopic above 5 cd/m^2, mesopic 0.005 to 5 cd/m^2, scotopic below 0.005 | CIE 191:2010 |
| Luminous efficiency | photopic V(lambda) peak 555 nm, 683 lm/W; scotopic V'(lambda) peak 507 nm, 1,700 lm/W | CIE 1924 / 1951; tables from CVRL in `src/cie_tables.rs` |
| S/P ratio | 1.41 for illuminant A (2,856 K), 2.45 for a 6,504 K blackbody, up to 3.5 for Rayleigh sky light | computed here; A matches the lighting-practice value |
| Rod share of vision | sigma = 0.04 / (0.04 + L): 0.5 at 0.04 cd/m^2 | Hunt 1995, as used by Krawczyk, Myszkowski and Seidel 2005 (SCCG) |
| Light adaptation time constants | cones 0.1 s, rods 0.4 s | Krawczyk et al. 2005 (via Krawczyk 2007 thesis) |
| Dark adaptation | cone plateau after about 5 to 8 min; rod-cone break 12 to 13 min after the brightest pre-adaptation, earlier after dimmer light; textbook "complete" 30 to 40 min, 4 or more log units | Hecht, Haig and Chase 1937, J. Gen. Physiol. 20(6):831 |
| Rod recovery rate | "S2" slope 0.24 log10 units per minute (rate-limited by the retinoid cycle) | Lamb and Pugh 2004, Prog. Retin. Eye Res. 23:307; 2006, IOVS 47:5138 |
| Acuity vs adaptation | highest resolvable frequency 17.25 atan(1.4 log10 L + 0.35) + 25.72 cycles/deg: 47.5 at 100 cd/m^2, 4.3 at full-Moon level, 2.0 under a moonless sky | Larson, Rushmeier and Piatko 1997, IEEE TVCG 3(4) eq. 15, fit to Shlaer 1937 |
| Threshold vs intensity | photopic (Blackwell) and scotopic (Hecht) piecewise fits; Weber's law (5.6% contrast) in daylight | Ferwerda, Pattanaik, Shirley and Greenberg 1996, SIGGRAPH |
| Disability glare | L_veil / E = 10/theta^3 + (5/theta^2 + 0.1 p/theta)(1 + (A/62.5)^4) + 0.0025 p sr^-1, theta in deg (0.1 to 100), A age, p pigmentation 0 to 1 | CIE 146:2002 (Vos and van den Berg 1999) |
| Glare in rendering | ciliary corona and lenticular halo from the eye's own optics; temporal flicker of the corona from pupil and lens fluctuation | Spencer, Shirley, Zimmerman and Greenberg 1995, SIGGRAPH pp. 325-334; Ritschel et al. 2009, CGF 28(2):183 |
| Night colour | moonlit scenes look bluish to many observers; modelled as rod intrusion into colour pathways; graphics practice tints rod signal at about (x, y) = (0.25, 0.25) | Cao, Pokorny, Smith and Zele 2008, Vision Research 48(26):2586; Kirk and O'Brien 2011, ACM TOG 30(4); Jensen et al. 2000, "Night Rendering" (UUCS-00-016) |
| Temporal integration | about 20 to 30 ms photopic, about 100 ms for rods (Bloch's law) | Webvision, "Temporal resolution" |
| Smooth pursuit | gain about 0.9 up to roughly 90 deg/s | Lisberger, review (PMC3601599) |
| Near point, unaided resolution | about 10 cm (young adult); 1 arcmin at 25 cm = 73 um per bar | standard optometry |

### The microscope (B6)

| Objective | Lateral resolution, Abbe lambda / (2 NA), 550 nm | Wave term of depth of field, lambda n / NA^2 |
|---|---|---|
| 4x / 0.10 | 2.75 um | 55 um |
| 10x / 0.25 | 1.10 um | 8.8 um |
| 20x / 0.40 | 0.69 um | 3.4 um |
| 40x / 0.65 | 0.42 um | 1.3 um |
| 100x / 1.40 oil | 0.20 um | 0.28 um (n = 1.515: 0.43 um) |

Total depth of field adds the detector term n e / (M NA) (Inoue; Nikon MicroscopyU, whose own table does not match its formula, so compute rather than copy). Scale of the subject (S8): epidermal cells 10 to 20 um wide, stomatal pore about 14 x 2.5 um, 72 stomata per mm^2. A 10x/0.25 objective resolves the pore; its 9 um depth of field shows one cell layer sharp and the mesophyll below blurred, which is the "optical sectioning" S8 found missing.

**What a microscope sees of an intact blade.** S8's convincing "brightfield" look is an *epidermal peel*: a single cell layer peeled off and viewed in transmitted light. An intact grass blade is several cell layers of light-scattering mesophyll (thickness UNVERIFIED, of order 0.2 mm); transmitted light through it is a diffuse green glow with dark veins, not crisp cells. Seeing the cells of *the same blade*, still on the plant, is reflected-light (epi-illumination or ring light) microscopy at low NA, or confocal autofluorescence. Peeling the epidermis would contradict "the same blade every time" unless it is an event (ADR 0007). Decision needed (open question 1).

## Representation per scale band

The observer model does not change with band; what changes is which optical effects are non-negligible and which instrument is physically required.

| Band | Camera observer | Eye observer | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Exposure for a sunlit planet beside black space: metering must exclude space (a matrix meter would overexpose the Earth). Motion blur negligible (v/d capped). DOF none (hyperfocal). Glare from the Sun when in view | Adaptation to the sunlit disc; the eye adapts locally, so a global adaptation leaves space pure black, which is correct for a photopic observer (stars invisible beside the lit Earth) | none: same passes |
| B1 to B3 (200 km to 100 m) | Aerial-perspective scenes: exposure, white balance (daylight by default), noise, vignetting; motion blur from shutter at speed (stress path below) | Adaptation, glare near the Sun, twilight mesopic shift; no rendered motion blur (see "Motion") | none |
| B4 (100 m to 1 m) | DOF begins to matter (focus at 1 m, f/8, 24 mm: near limit 0.5 m) | Eye DOF exists (3 mm pupil, about 0.3 D tolerance: 0.77 to 1.4 m at 1 m focus) but is rendered only with gaze tracking | none |
| B5 (1 m to 1 mm) | Macro: DOF under 1 mm at 1:1; diffraction at f/16 spans several pixels; the lens and sensor become the image | Unaided eye limit: 73 um at 25 cm; below about 1 mm the eye observer switches to a loupe (10x, eye-limited resolution 7 um) | At 1 mm the "eye" becomes eye + loupe; at 0.1 mm both observers switch to the microscope. The switch is a change of instrument, so it is announced to the user (no silent blend); `flight-camera` exposes the instrument state |
| B6 (1 mm to 10 um) | Microscope with a camera on the trinocular port: NA-limited PSF, depth of field from the table above, camera noise and response | Microscope with eye at the eyepiece: same objective, eye adaptation to the eyepiece luminance | terminal |

## Inputs

- `color.hdr` (render-core): linear Rec.709 radiance x `pre_exposure`, `Rgba16Float`. **Proposed (task 0002):** alpha = scotopic radiance (sum of spectral radiance x V'(lambda) x 5 nm, in W m^-2 sr^-1, times `pre_exposure`), written by layers that have spectra and estimated from RGB (`photometry::SCOTOPIC_FROM_REC709`) by the rest.
- `vis.depth`, `vis.motion` (render-core): depth of field and motion blur.
- `CameraState` (flight-camera): FOV, focus distance, velocity; instrument (eye, loupe, microscope objective) once B5/B6 exist.
- Glare sources (celestial): direction, illuminance at the observer after the atmosphere's transmittance, colour. At M2 the Sun and the Moon; later Venus and Jupiter for dark-adapted views.
- Reference photo metadata (bench): EXIF (f-number, exposure time, ISO, focal length, white balance), camera model, and when available the RAW file (DNG) for a linear comparison.
- Observer state per golden frame (bench path file): see Determinism.

## Outputs (contract)

**Units.** All observer inputs are absolute (W m^-2 sr^-1 per Rec.709 channel). Photopic luminance in cd/m^2 is `683 * dot(rgb, (0.2126729, 0.7151522, 0.0721750))`, exact for spectra integrated with the CIE 1931 2 deg functions.

**`pre_exposure`** (written into render-core `frame.uniforms` for the next frame): `0.0625 * 683 / L_adapt`, L_adapt in cd/m^2 the camera's metered level or the eye's adaptation level. The adaptation level lands at 0.0625 in `color.hdr`, which keeps the noon Sun disc (1.2 x 10^9 cd/m^2, 2.4 x 10^5 times a 5,000 cd/m^2 adaptation level) at 1.5 x 10^4, under the f16 maximum of 65,504 with 3x margin, while 10^-4 of the adaptation level still has about 1% precision in f16 subnormals. Implemented: `Observer::pre_exposure`.

**GPU resources:**

| Resource | Format | Meaning |
|---|---|---|
| `color.display` | `Rgba8Unorm`, output resolution | final pixels, sRGB-encoded (written as bytes by a storage write, so the format is not `*Srgb`); what the bench scores and the window presents |
| `camera_optics.histogram` | 128 x u32 | log2-luminance histogram, bins of 0.42 stop from 10^-6 to 1.7 x 10^10 cd/m^2, integer atomics (deterministic) |

**CPU API** (`stw-camera-optics`, implemented in this slice):

```rust
pub enum Observer { Camera(CameraObserver), Eye(EyeObserver) }     // microscope: task 0007
pub struct CameraObserver { settings: CameraSettings /* N, t, ISO */, white_balance: [f64; 3],
    full_well_iso100: f64, read_noise_e: f64, vignetting: bool, vignetting_exp: f64 /* cos^n */,
    lens_sigma_px: f64, chroma_sigma_px: f64, lateral_ca: [f64; 2], distortion: f64,
    veiling_glare: f64, sharpen: f64, noise_chroma: f64, seed: u32,
    response: CameraResponse, look: Option<Look> /* None = photo-matched camera */ }
pub struct PhotoCamera { /* the measured photo signature (camera-optics-0015) */ }  // ::MEASURED, ::CLEAN
impl CameraObserver { fn with_photo_signature(self, &PhotoCamera) -> Self }
pub struct Look { exposure_stops: f32, grade_power: f32, grade_saturation: f32, dither: bool,
    highlight: [f32; 3] /* start, end stops, strength */, wb_adaptation: f32 }   // Look::AGX, Look::CINEMATIC
pub fn agx_display(rgb, &Look) -> [f32; 3];                  // CPU mirror of the shader's AgX
pub struct EyeObserver { state: EyeState, display: Display, age: f64, pigmentation: f64,
    scotopic_tint_xy: [f64; 2], glare: Vec<GlareSource> }
pub struct EyeState { adapt_log: f64, cone_limit_log: f64, rod_limit_log: f64 } // plain data, serialisable
impl EyeState { fn steady(l) -> Self; fn step(&mut self, metered_l, dt_sim_s) }
pub struct CameraOptics;   // registers passes into render-core's FrameGraph
impl CameraOptics {
    fn new(gpu, graph, w, h) -> Self;                         // imports color.display, histogram
    fn set_frame(&mut self, gpu, &Observer, &ViewParams, pre_exposure, frame_index);
    fn after_frame(&mut self);                                // starts the histogram readback
    fn poll_histogram(&mut self, gpu) -> Option<(u64, Vec<u32>)>; // never waits
}
pub fn metered_luminance(hist, lo, hi) -> Option<f64>;       // geometric mean between percentiles
impl ExposureProgram { fn settings_for(&self, metered_l) -> CameraSettings }  // shutter, then ISO, then underexpose
```

**Passes** (one dispatch each): `camera_optics.meter_clear` (copy), `camera_optics.meter` (histogram), `camera_optics.meter_readback` (copy into a 4-slot ring, mapped asynchronously; adaptation lags 1 to 3 frames, far below the 0.1 s fastest time constant), `camera_optics.observe` (radiance to observer signal: exposure, white balance and vignetting for the camera; cone and rod signals, Ferwerda threshold scaling and CIE glare for the eye), `camera_optics.glare_down` and `camera_optics.glare_conv` (camera veiling glare on a 32-px grid, one workgroup per texel; dispatched only when the glare fraction is above 0), `camera_optics.blur_h` and `camera_optics.finish` (separable lens PSF core with the camera's sharpening and a wider chroma PSF, or night acuity; then veiling glare mix, sensor noise (white, or demosaic-correlated with chroma noise reduction) and response curve, or highlight roll-off; sRGB encode). `observe` resamples `color.hdr` per channel when the lens has distortion or lateral chromatic aberration.

### Determinism (bench)

- Discrete decisions: none in the observer. Measured on the demo: the reference GPU and llvmpipe give the same bytes in smooth regions and noise (mean difference 0.02 to 0.06 of 255); only the demo scene's one-pixel stars and disc edges differ (a float inclusion test in the demo, not in the observer). Noise is a pure function of (pixel, frame index, seed) through integer hashing (test `camera_noise_is_deterministic`: identical bytes for the same frame index). The histogram uses integer atomics, so its counts do not depend on thread order; a pixel can still change bin between GPUs (continuous input), within the stated tolerance of rule 3.
- **Time-varying state is never derived from wall clock.** `EyeState::step` takes simulation seconds. A golden frame names its observer state explicitly in the path file, either `observer = { kind = "eye", adapt_cd_m2 = 0.004, cone_limit = ..., rod_limit = ... }` or `observer = { kind = "camera", f_number = 8, shutter_s = 0.004, iso = 100 }`, or `observer_replay_from = <frame>` (state integrated at the path's fixed time step from a fixed start, like clouds' warm-up rule). The bench records the state it used in the scorecard. Auto-exposure feedback through the histogram therefore never makes a golden frame history-dependent.

### What is physical and what is a game effect

| Effect | Camera observer | Eye observer | Verdict |
|---|---|---|---|
| Exposure, response curve, white balance | yes, from EXIF or the auto program | adaptation instead | physical |
| Sensor noise (shot + read) | yes | no (visual noise at absolute threshold is real but unmodelled: open question 4) | physical |
| cos^4 vignetting, lens MTF, distortion, lateral chromatic aberration | per lens profile, only to match a reference photo's lens | none (the visual system compensates) | physical for the camera; **as a style effect it reduces realism** |
| Lens flare (ghosts) | only from a modelled lens (Hullin 2011), only with the Sun in or near the frame | never (the eye has one lens; it has corona and halo instead) | physical when modelled; generic sprite flares are a game effect |
| Bloom | replaced by the lens's veiling glare PSF (energy-conserving, a few % of energy) | replaced by the CIE 146 / Spencer glare PSF | **threshold-and-Gaussian bloom is a game effect: banned** |
| Diffraction spikes | from the aperture's blade count, in proportion to source brightness | ciliary corona (fine radial needles, Spencer 1995) | physical |
| Depth of field | thin lens from N, focus, focal length | only with gaze tracking (the viewer focuses where they look) | physical / conditional |
| Motion blur | shutter: blur = image motion x exposure time | none rendered (see below) | physical / omitted on purpose |
| Film grain, "cinematic" letterbox, heavy colour grading, sharpening halos | never | never | game effects: banned |
| Display look (AgX tone curve, restrained grade, TPDF dither; camera-optics-0014, `--look agx\|cinematic`) | opt-in, for shots to post; off by default and byte-identical when off | never | a display choice, not a camera measurement: **never used in any score against photos**, captions must say "look on" |
| Photo signature (lens PSF core, chroma PSF, demosaic-correlated noise with chroma noise reduction, cos^6 lens falloff; camera-optics-0015) | **on by default**, each part measured on the reference photos and on its own flag; `--clean-camera` turns all off, and `bench/mountains/render.sh` passes it (camera-neutral scoring, ADR 0035) | never | physical (a real camera and its JPEG engine) |
| Photographer's grade (`--look photo`, camera-optics-0015) | opt-in. Physical parts chosen for the look: more veiling glare (in place of bloom), a wide-open lens's falloff, slight barrel distortion. Grade choices: split tone, saturation x1.05, clarity | never | a display choice: **never scored**, captions must say "look on" |

### Motion at 1000 mph

Stress path (flight-camera): 447 m/s, 100 m above ground, pitch -15 deg, 60 deg vertical FOV at 1080p (0.056 deg per pixel). The ground point at screen centre is 386 m away and sweeps at 17 deg/s; the ground at the bottom edge (45 deg down, 141 m away) at 128 deg/s.

- **Camera:** blur length = angular rate x exposure time. At 1/1000 s: 0.3 px at the centre, 2.3 px at the bottom edge. At 1/60 s (video): 5 and 38 px. Rendered as a velocity-buffer blur (task 0006).
- **Eye:** render no motion blur. The viewer's visual system integrates over 20 to 100 ms by itself, and it tracks what it looks at (pursuit up to about 90 deg/s), so pre-blurring would smear exactly the object the viewer follows. The cost is visible strobing (phantom arrays) at the bottom edge, where the image jumps 23 px per 10 ms frame. Whether a short "display shutter" blur (the gap between frames) looks more real is a measured question, not a default: human A/B study in task 0006.
- **VR:** never render camera motion blur. Head rotation is stabilised on the retina by the vestibulo-ocular reflex; any rendered blur from head motion smears what the eye holds still.

### VR (the `xr` layer will consume this)

- The headset delivers about 100 cd/m^2 to the eye (Quest 3 about 100 nits by press measurement; Apple Vision Pro about 100 nits at the eye by optical estimate (Guttag 2024); both UNVERIFIED). The user's own eyes adapt to the headset, so they perform **light adaptation for every change the panel can reproduce**. Simulating fast light adaptation on top would double it. In VR the eye observer keeps only what the panel cannot reproduce: absolute level (photopic, mesopic, scotopic appearance via the threshold mapping), slow dark adaptation (minutes: the panel cannot produce scotopic luminance to train the user's rods), glare from sources far above panel peak, and acuity loss at night.
- Depth of field only with eye tracking; the panel's fixed focal distance (vergence-accommodation conflict) is the `xr` layer's problem.
- Rendered glare remains necessary: the eye's own glare from a 100 cd/m^2 panel is negligible next to the Sun's.

### Spectral vs RGB (ARCHITECTURE.md open question 8), from the observer's side

- Photopic luminance from RGB: exact (tested to 2e-4).
- Rod signal from RGB: 0.4 to 8.4% error for broadband spectra, 30% to 29x for narrowband (airglow lines). Needs the proposed fourth channel; cheap (alpha exists), but every writer of `color.hdr` must follow it (ADR, task 0002).
- Camera sensor from RGB: a 3x3 matrix per camera approximates its spectral sensitivities; the error must be measured against a spectral render (Mitsuba 3 with measured sensitivities, Jiang et al. 2013) on a colour chart before photo matching trusts colour (task 0003).
- Conclusion: RGB real-time is enough for cones and for cameras within a measured matrix error; rods need one extra spectral channel, not a spectral renderer.

## Budgets

The post line in ARCHITECTURE.md section 6 is 0.7 ms; render-core takes 0.3 ms for TAAU, leaving **0.4 ms for camera-optics**.

| Pass | Worst case | Target ms (1080p) |
|---|---|---|
| meter (histogram) + readback | every frame | 0.03 |
| observe (exposure, cones, rods, analytic glare) | every frame | 0.06 |
| blur_h + finish (acuity or lens blur, noise, curve, encode) | radius up to 24 px at night | 0.08 |
| glare convolution of bright pixels (task 0005) | Sun in view | 0.10 |
| DOF (task 0006, B4 to B6 only) or motion blur (camera only, at speed) | never both in one band at once | 0.13 |
| **Total** | | **0.40** |

Measured in this slice (demo frame, no DOF or convolution glare yet): 0.11 to 0.19 ms p50, 0.29 to 0.35 ms p99; the p99 spread comes from the blur passes on a loaded machine (blur_h p50 0.03 ms, p99 up to 0.15 ms). Inside the 0.4 ms line, but the two unbuilt rows (0.23 ms) will not fit on top of today's p99: they must come in under budget or the blur moves to half resolution. VRAM: 2 transient `Rgba16Float` targets at 1080p (16.6 MB, pooled by the frame graph), `color.display` 8.3 MB, histogram and readback 2.5 KB. Disk: 0 (CIE tables 9 KB of generated Rust).

Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450), all passes: 0.09 to 0.10 / 0.09 to 0.10 in every Dive pose and review view. The RTX 4070 SUPER has not been timed on this build.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `optics.exposure_err` (physics): display value of a uniform neutral scene at the metered luminance vs the analytic chain (ISO 12232 saturation, K = 12.5, q = 0.65, response curve) | `tests/gpu.rs::camera_exposure_is_absolute` (2,000 cd/m^2, f/8, ISO 100), llvmpipe | <= 2% | **0.06%** (0.1800 vs 0.1801 linear) |
| `optics.scotopic_rgb_err` (physics): rod signal from RGB vs V'(lambda) integration | `photometry::tests::scotopic_from_rgb_error`, 27 broadband and 5 narrowband spectra | broadband <= 10% (gate), narrowband <= 5% once the rod channel exists | **broadband max 8.4%** (leaf under 2,500 K), typically 1 to 4%; narrowband 30% to 2,886% |
| `optics.dark_adaptation_err` (psychophysics): rod-cone break time after bright light, and time to reach the dark-sky level | `eye::tests::dark_adaptation_landmarks` | break 12 to 13 min (Hecht 1937); full adaptation 30 to 40 min | break **12.1 min**; dark-sky level (1.7e-4 cd/m^2) after **17.8 min**; the model has no slow "S3" phase, so the absolute threshold is reached too early (open question 3) |
| `optics.psychophysics_err` (psychophysics): rendered threshold contrast, acuity and colour loss vs TVI (Blackwell, Hecht), Shlaer acuity, CIE 191 mesopic photometry, Cao 2008 rod colour data | `bench/scenes/camera-optics/psychophysics` (gratings and patches at 10^-5 to 10^4 cd/m^2) | each within 0.1 log unit | not measured (task 0004) |
| `optics.photo_luminance_err` (data accuracy): median absolute log2 error of rendered vs photographed luminance on sky and rock patches, after applying the photo's EXIF exposure, compared in linear RAW space | photo-matched views (research 04 section 6), clear-sky subset | <= 0.3 stop (provisional) | not measured (task 0003; needs atmosphere and terrain) |
| `optics.photo_chroma_err`: mean Delta u'v' of the same patches | same | <= 0.01 | not measured |
| `optics.render_vs_device_heldout` (data accuracy): median absolute error of frame CIELAB L* mean / p5 / p95 / C* mean, engine response applied to held-out linear scenes vs the devices' own JPEGs | HDR+ (36 phone scenes), raw.pixls.us (34 camera scenes), `tools/hdrplus_fit.py` | none yet (population spread is the floor) | DoRF: phones 9.8 / 4.5 / 15.5 / 2.9, cameras 5.9 / 3.0 / 6.7 / 2.2 (camera-optics-0003) |
| `optics.photo_sky_lum_ratio`: photo / render display luminance of clear-sky boxes at the photo's EXIF exposure | vv003, vv010, vv002 (`tools/sky_compare.py`) | 1.0 (+-0.6 stop is the measured camera spread) | DoRF 1.40 / 0.95 / 0.74 (mean abs log2 0.33) |
| `optics.glare_veil_err` (physics): veiling luminance around a point source vs CIE 146 at 1, 3, 10, 30 deg | `bench/scenes/camera-optics/glare-point` | <= 10% | analytic sources: exact by construction; image convolution not built |
| `optics.motion_blur_len_err`: rendered blur length vs analytic (angular rate x shutter) | `stress-1000mph-100m`, camera at 1/1000 and 1/60 s | <= 0.5 px | not measured (task 0006) |
| `optics.microscope_cutoff_err`: MTF cutoff of the rendered PSF vs 2 NA / lambda | `bench/scenes/camera-optics/microscope-target` | <= 5% | not measured (task 0007) |
| `optics.look_cost_ms`: extra GPU time of `--look cinematic` in `camera_optics.finish`, 1080p | Dive frames 3400-3800, `tools/co14_time.sh` | < 0.1 ms on the 4070 SUPER | **+0.007 ms** p50 on the L40S with the highlight shoulder (0.0218 to 0.0290 ms; +0.005 before it); 4070 SUPER not measured |
| `optics.photo_classifier_p` (camera-optics-0015): mean photo probability of render tiles (sky and ranges, top 45% of the frame) under a logistic regression on 16 image statistics trained on 25 photos vs the main-branch renders; and the leave-one-image-out accuracy when retrained on the new renders | vv009, vv001, vv014, owner 15:00 and 20:30 (`tools/photo_signature.py --top 0.45`) | p towards the photos' (0.9+); retrained accuracy towards 0.5 | p **0.27 -> 0.82** (base LOIO vs after); retrained accuracy 0.967 -> **0.933** (still separable: JPEG 8x8 grid, content) |
| `optics.sky_noise` (camera-optics-0015): sky noise rms (finest diagonal Haar, codes), chroma share, spectrum slope (log2 high over mid band) | vv009, vv001, vv014 sky (`tools/photo_pairs.py`) | photos 0.56 to 0.71 / 0.22 to 0.32 / -2.8 to -1.6 | before 1.16 to 1.30 / 0.87 to 0.93 / -0.4 to +0.2; **after 0.71 to 0.82 / 0.38 to 0.44 / -2.2 to -1.7** |
| `pass.camera_optics` GPU ms p99 (sum of passes) | `dive-orbit-to-grass`, `stress-1000mph-100m` | <= 0.4 ms | Dive frames 3400-3800, 1080p, L40S at full clock (camera-optics-0015): clean camera 0.093 / 0.094 ms p50 / p99, **photo signature (default) 0.179 / 0.183**, `--look photo` 0.238 / 0.243; 4070 SUPER not measured. Older: paths not built. Demo frame, 1080p: camera **0.12 / 0.31 ms** p50 / p99; eye with Sun glare **0.11 / 0.29**; eye at night with 15-px acuity blur **0.19 / 0.35** (see Log for conditions) |

### Contract tests

`src/contract_tests.rs` compiles `optics.slang`'s own text as C++ (`render-core/tests/support/slang_cpu.*`) and runs meter, observe, blur and finish on the CPU, so no GPU is needed. render-core's `tests/taau_contract.rs` does the same for ADR 0024 and lists its promises itself.

| Promise | Test |
|---|---|
| 0013.1 `pre_exposure` = 0.0625 x 683 / L_adapt; noon Sun fits f16, 1e-4 of the level resolved to 1% | `pre_exposure_puts_the_adaptation_level_at_a_sixteenth` |
| 0013.1 every writer multiplies by it | none here: each writer's own layer |
| 0013.2 the score reads the camera's `color.display`, never the eye's | none: a rule for bench, not code |
| 0013.3 golden frames name their observer state | **not built**: no file under `bench/` has an `observer` field, so there is nothing to test |
| 0013.3 no observer state from wall clock | `noise_is_replayable_and_unbiased`, `eye_state_does_not_depend_on_the_frame_rate` |
| 0013.4 rods are `SCOTOPIC_FROM_REC709 . rgb` | `rods_come_from_rgb` |
| 0013.5 `color.hdr` alpha is reserved | `hdr_alpha_does_not_reach_the_picture`; TAA carries it: `alpha_is_resolved_too` |
| 0013.6 switch-on at 0.1 log10 rod error | `photometry::tests::airglow_rod_channel`; the night golden path does not exist |
| Meter rule N^2 / t = L S / K, no jump | `exposure_follows_the_light_by_the_meter_rule`; easing over time: apps/stw `exposure_eases_to_the_light_and_never_jumps` |
| Shader histogram = Rust bins | `shader_histogram_is_the_meter_s` |
| Order of brightness, monotonic channels | `tone_curve_keeps_the_order_of_brightness`; open: `shadow_chroma_does_not_step` |
| Hue, no neon, no early clipping | `strong_colours_keep_their_hue` (a pin of today's values), `no_channel_clips_before_the_stated_level` |
| 0023 gains make the light on a level card neutral, green 1 | `grey_card_in_full_sun_is_grey_and_at_the_metered_level`, `gains_neutralise_any_light` |
| 0023 same light, same gains, whatever the picture shows | `gains_come_from_the_light_alone`, apps/stw `white_balance_ignores_the_picture` |
| 0023 low sun keeps cool shade, not navy | `partial_white_balance_ends_navy_shade`; open: `low_sun_white_balance_does_not_make_shade_navy` |
| 0023.3 light checks read `color.hdr` or `--wb d65` | none: a rule for people |
| 0048 0.5% camera wing, normalised, taken from the disc | `camera_disc_glare_adds_no_energy` |
| 0048 occlusion, dimming and the 1 cd/m^2 threshold; out of metering | `disc_glare_follows_the_visible_light` |
| 0048 eye: 0.141 over the hemisphere, 14% from the core | `eye_disc_glare_integral_is_the_stated_share` |
| 0048 second halo behind terrain | none here: atmosphere's composite |

## Reference material for evaluation

- Lagarde and de Rousiers 2014, "Moving Frostbite to Physically Based Rendering", SIGGRAPH course notes v3.2, section 5.1 (exposure).
- ISO 12232 (sensitivity), ISO 2720 (exposure meters), EMVA 1288 (sensor characterisation).
- Jiang, Liu, Gu and Susstrunk 2013, WACV (camera spectral sensitivities database); Grossberg and Nayar, EMoR (camera response); Foi et al. 2008 (noise model).
- Ferwerda, Pattanaik, Shirley and Greenberg 1996, "A model of visual adaptation for realistic image synthesis", SIGGRAPH; Larson, Rushmeier and Piatko 1997, IEEE TVCG 3(4):291; Ward 1994, Graphics Gems IV pp. 415-421; Pattanaik et al. 2000, "Time-dependent visual adaptation for fast realistic image display", SIGGRAPH; Irawan, Ferwerda and Marschner 2005, EGSR (adaptation state in tone mapping); Krawczyk, Myszkowski and Seidel 2005, SCCG; Kirk and O'Brien 2011, ACM TOG 30(4); Mantiuk, Daly and Kerofsky 2008, "Display adaptive tone mapping", SIGGRAPH.
- Hecht, Haig and Chase 1937; Lamb and Pugh 2004 and 2006; Shlaer 1937; CIE 191:2010; CIE 146:2002 and Vos 2003, Clin. Exp. Optom. 86(6); Cao et al. 2008.
- Spencer et al. 1995; Ritschel et al. 2009; Hullin et al. 2011; Thompson, Shirley and Ferwerda 2002, JGT 7(1) (night scenes: blue shift, noise, acuity).
- Microscopy: Nikon MicroscopyU, "Depth of field and depth of focus" (formula only); Inoue and Spring, *Video Microscopy*.
- Evaluation only, never runtime: RAW photographs (DNG) with EXIF from the Wasatch and Salt Lake Valley for photo-matched views; calibrated all-sky night photometry (NPS Night Skies program); real epidermal micrographs and SEM images of fescue and wheat leaves (for the B6 look).

## Open questions

1. **B6 instrument.** Decided 2026-12-11 (owner: "whatever looks best, not plasticky"; lead): the hero microscope view is **transmitted brightfield of an epidermal peel** (S8's look: lit cell walls, stomata, green chloroplasts). The dive takes the peel as a recorded world event at that blade, so the blade keeps a small peeled patch and scale consistency holds. Reflected light of the intact blade stays available as a second mode, gated on realism against reference micrographs so it never ships looking plastic (wax cuticle and subsurface scattering are required, not optional).
2. **Display adaptation level.** Ward and Ferwerda put the viewer's adaptation at half the display peak; then a daylight scene's adaptation level shows at 50% of peak (sRGB 0.74), brighter than the 18% photographic convention (visible in gallery 270, right column). Which matches "being there" better is a human-study question; the eye's metric suite cannot answer it.
3. **Dark adaptation beyond the S2 phase.** The model's linear rod recovery reaches the dark-sky level in 18 min; real recovery slows ("S3") and continues to 30 to 40 min. Add the rate-limited rhodopsin model of Lamb and Pugh instead of a slope.
4. **Night visual noise** (Thompson et al. 2002 add it). Rod photon noise at absolute threshold is real; is it visible enough to render? Psychophysics first.
5. **The blue shift** is a perceptual effect with mixed evidence (Cao 2008 finds rod contributions linear with rod contrast; not all observers report blue). Default tint (0.25, 0.25) follows graphics practice; task 0004 tests it against Cao's data.
6. **Ferwerda TVI constants** were transcribed from later literature; the original PDF was unreachable on 2026-12-10 (task 0004 verifies them).
7. **Metering zone for B0.** A camera would expose for the lit Earth with space excluded (spot or highlight-weighted). Which program does the Dive's camera observer use from orbit?
8. **Should `pre_exposure` move to the GPU** (exposure computed and applied without readback, as many engines do)? Kept on the CPU for determinism and testability; revisit only if the 1 to 3 frame lag shows.

## Log

- 2026-12-10: spec written and first slice implemented (claude-agent-optics). M0 to M1. Crate `stw-camera-optics`: CIE 1931 and 1951 tables (CVRL), photometry with measured RGB-to-rod error, ISO exposure and metering, two-mechanism eye adaptation model, CIE disability glare, Ferwerda threshold mapping, six render-core passes. Tests: 12 unit, 3 device tests on llvmpipe (exposure 0.06% error, deterministic noise, night tint). Gallery 270 (camera vs eye from afternoon to moonless night) and 271 (dark adaptation curves). Timing: `tools/gpu-lock optics-demo bench --frames 600 --ballast 3000`, RTX 4070 SUPER, 57 of 57 NVML samples at P0, 2,700 to 2,820 MHz, GPU busy median 74% (a 1.5 ms ballast pass keeps the clock up; below the bench's 90% rule, so treat as indicative), load average 35 to 62 from other agents, desktop in use. Per pass p50: meter 0.019, observe 0.021 to 0.023, blur_h 0.033 (0.078 with the night blur), finish 0.024 to 0.056, clears and copies 0.009 ms.
- 2026-12-11: atmosphere-0013 (claude-agent-sky7). `CameraObserver::response` (`CameraResponse::StandIn` default, `DorfDigitalMedian`): the median of DoRF's 25 digital-camera curves (Grossberg and Nayar 2003) fitted as `x^n / (x^n + k^n) (1 + k^n)`, n 1.0976, k 0.2343 (rms 0.004), irradiance scale anchored to ISO 12232 SOS (meter's 10.4% -> 118/255). The stand-in lifts the darkest stops 3 to 4x above measured cameras (0.145 vs 0.034 at 1% of saturation), which is most of the washed-out look. Used by the Valley View profile (`apps/stw --stand`, also without vignetting); the Dive default is unchanged. Against clean-day valley photos the sky boxes' dE2000 fell 14.2 to 10.0 (atmosphere experiments.jsonl). No timing change measurable (camera_optics p50 0.095 vs 0.098 ms, L40S).
- 2026-12-11: atmosphere-0014 (claude-agent-sky8), apps/stw only, no change to this crate. **Auto white balance** (`apps/stw --wb scene`, Valley View profile default): `CameraObserver::white_balance` set each frame to the gains that make the light on a level grey card at the camera neutral (atmosphere's sun irradiance times cos plus the SH9 sky irradiance; green 1). At the Valley View (5,835 K) gains R 0.904, B 1.068; sky chroma +3.7, display dE vs clean-day photos 7.67 to 7.33. **`--exif N,T,ISO`** fixes the camera to a photo's exposure for photo-matched views. Measured with it at photo vv003 (Sony DSC-H300, f/9 1/320 ISO 80): sky hue within 1 deg, but the photo is 1.18 to 1.34x brighter and 27% more chromatic than the engine at equal exposure on a clean day: the JPEG rendering of a consumer camera (REI-style brightness, saturation), the open part of task 0003. Note for 0003: the DoRF anchor (`x = 1.4677 c`) puts the meter's 10.4% of saturation at 118/255; ISO 12232 SOS puts 118/255 at H = 10/S, 12.8% of saturation, so the anchor is 1.23x (0.3 stop) brighter than an SOS-exact camera, and the vv003 photo is about 1.25x brighter still. Needs a measured population of camera JPEG renderings (as DoRF is for tone), not a fit to one photo.
- 2026-12-11: camera-optics-0003 (claude-agent-camera3), Valley View camera. Tested whether a real consumer camera or phone rendering explains the owner's "dim, flat" view, using RAW+JPEG pairs from the devices themselves, not our renders: the HDR+ burst subset (Hasinoff et al. 2016: 153 Google phone bursts, merged linear DNG vs the phone's final JPEG; 82 daylight) and raw.pixls.us (282 camera raws with each camera's embedded JPEG; 69 daylight). Tools: `tools/hdrplus_fetch.py`, `hdrplus_pairs.py` (DNG colour pipeline, gain map, registration), `rpu_pairs.py`, `hdrplus_fit.py` (meter-relative and absolute curves, held-out frame stats), `hdrplus_local.py` (bilateral-grid local operator), `sky_compare.py`, `frame_stats.py`, `cam_sheet.py`, `vv_shots.sh`. Data under `$STW_DATA/derived/camera-optics/` (pod). Findings, all on held-out scenes:
  - At a matched meter, real devices render **darker** than our DoRF chain, not brighter: phone JPEGs have frame L* 42 against DoRF's 51 on the same linear scenes, and cameras 47 against 50. Cameras put the metered level at 8.9% of saturation (median; p25 to p75 5.1 to 11.8%), against ISO's 10.4%.
  - Saturation is not consistent between device types: phones are 1.26x more chromatic than DoRF, cameras 0.90x.
  - In CIE L*, DoRF already matches the phone JPEGs' contrast at every spatial scale (0.91 to 1.09). A fitted local tone-mapping operator (bilateral grid, Chen et al. 2007) flattened it to 0.71 to 0.86, so it was not built on the GPU.
  - Photo-matched sky at EXIF exposure, photo/render luminance: 1.40 / 0.95 / 0.74 (vv003 / vv010 / vv002). That is inside the measured camera-to-camera spread, so a single photo cannot fit a camera.
  - Conclusion: the camera is not what makes the view dim or flat. DoRF stays the Valley View default; with clouds the owner frame is at L* 57 to 59, inside the photos' 54 to 59. The measured alternatives are flags: `--response phone` (HDR+ median curve, saturation 1.48) and `--response camera` (raw.pixls.us median, 0.98). Both apply a per-channel curve of the signal over the metered level, no sensor clip; constants are in `pass.rs`. `--exif` now turns auto white balance on without `--stand`. ADR 0023 (Proposed) makes AWB the default everywhere (gallery 1012). Gallery 1010 to 1012. Not timed: the new modes add one 15-knot lookup per channel in `finish`.
- 2026-12-11: camera-optics-0009 (claude-agent-camera3), vv014 far black pixels. rock1 measured them at Lab 19.9/+4.7/-23.5 against libRadtran's 13.8/+1.9/-14.9 (white-relative). `tools/frame_to_radiance.py` inverts DoRF, the WB gains and the exposure (683 / (1.2 x 2^EV100)) from a PNG plus `--stats`. With trees-conifer debug mode 6 (ground black before aerial perspective), the GPU path radiance comes out at 0.87 to 1.13x libRadtran in G (rows at about 3.0 to 3.4 km; depth not sampled). No stage after the atmosphere adds radiance. Pushing libRadtran's own radiance through the engine stages: AWB 13.7/+0.9/-12.7 (less blue); auto exposure puts sun-facing white at 2.02x saturation, giving 21.5/+1.1/-16.0; DoRF read as sRGB gives 20.3/+6.5/-27.0. So the "excess" is how the comparison is made, not an engine bug. Compare physics against `color.hdr` or inverted frames. Against the photo itself the darkest mountain pixels are still lighter and bluer (8.6/-3.5/-4.8 photo, 14.4/+1.4/-15.2 engine, equal sky L*), which stays open: D80 tone curve, distance, polariser, and missing rock in the meter (task file).
- 2026-12-11: camera-optics-0010 (claude-agent-camera3), owner's "everything is so dull". `tools/dull_shots.sh`, `dull_metrics.py`, `dull_table.sh`, `hue_chroma.py`. The engine and the matched photos (vv014 solved pose, vv003, vv010, vv002, owner vs vv007) are compared by region, in display and in scene radiance. The contrast gap is already present in radiance: ground p95/p5 is 1.4 to 2.9 (engine) vs 6 to 8.5 (photos), local contrast is 3 to 5x lower at 2 to 64 px, and the valley views have no shade pixels at all. So it is scene: an empty uniform yellow valley floor, no rock on Olympus, blue forest shade. The camera matches cameras: auto EV is within 0.1 stop of EXIF on vv003 and vv010; cameras render 0.88x DoRF chroma at every hue, blue sky included (phones 1.28x for blue). No camera change. Sky B/G is 1.46 to 1.89 (engine, which matches libRadtran at AOD 0.05) vs 2.09 to 2.36 (photos); AOD 0.02 closes about a third. Still open: atmosphere/AOD of the day, or these cameras. Gallery 1014.
- 2026-12-11: camera-optics-0010 sky follow-up. `tools/sky_color_lrt.py` compares sky B/G relative to the grey-card light: libRadtran Rayleigh-only vs the day's AOD (AERONET NEON_ONAQ: 0.039 on 2016-06-20, 0.045 on 2015-07-05), the engine at the same AOD, and the photos. The two Sony H300 photos equal a Rayleigh-only sky (2.01 vs 2.01 at 10 deg) on a day with AOD 0.039. The D80 photo is bluer than Rayleigh-only (2.38 vs 2.23, R/G 0.34 vs 0.47), which no clear unpolarised sky can be. The H2 photo is 15% less blue than physics. So the bluer photo skies are those cameras' rendering, not our atmosphere. The engine is 2 to 6% below libRadtran in B/G at matched AOD (12% at 6 deg sunward): noted to atmosphere as minor.
- 2026-12-11: camera-optics-0011 (claude-agent-camera3), AWB vs real cameras, using `tools/awb_check.py`.
  - The engine AWB is illuminant-based (a level grey card under sun plus SH9 sky), not grey-world. Its gains match libRadtran's global horizontal light within 1.2% at all four views.
  - Camera gains implied by the sky (photo vs libRadtran, bounded by the day's AOD and Rayleigh only): B gain 1.03 to 1.20 (vv003), 1.01 to 1.42 (vv010), 1.17 to 1.29 (vv014) vs ours 1.07 to 1.11. The H2 (vv002) stayed warmer at 0.79 to 1.03.
  - Concrete reads near neutral in the H300 photos.
  - Vegetation b/r photo vs engine scatters +-40% in both directions by scene, so the vv014 green gap (0.79 vs 0.93) is canopy spectra and shade lighting, not white balance.
  - No change.
- 2026-12-12: camera-optics-0012 (claude-agent-camera3), vv014 shade too light and blue.
  - Measure: darkest 1% of the shaded slope over the sky at 20 deg (G channel). Depth comes from a DEM ray-march at the solved pose (`tools/vv014_depth.py`): the dark pixels are at 2.55 km, and the path is not terrain-shadowed.
  - Results: photo 0.087; libRadtran black-target path 0.108 (Rayleigh only) to 0.159 (AOD 0.05); engine 0.156 at AOD 0.05. So the engine's in-scatter is right, and the photo sits at or below the aerosol-free floor.
  - No camera black point: no pile-up at 0 in any photo, and the D80's own RAW+JPEG curve gives 0.071 against DoRF's 0.072.
  - What remains is the day (AOD 0.02 or less), the lens vignetting at the frame edge, or a polariser.
  - Population finding for later: camera JPEGs desaturate deep shadows (0.61x DoRF chroma at L* 2 to 8, against 0.85 in midtones).
  - No code change.
- 2026-12-12: camera-optics-0013 (claude-agent-camera3), two measured camera traits.
  - **Deep-shadow chroma reduction, on for every camera response** (`SHADOW_CHROMA` in `pass.rs`, `shadow_chroma` in `optics.slang`, `--no-shadow-chroma`): factors 0.72 / 0.92 / 0.94 / 1 at display L* 5 / 11.5 / 20 / 40, the population's JPEG/DoRF chroma divided by its midtone value. Midtone chroma is unchanged (0.997 to 1.000) and AWB is identical.
  - **Measured lens vignetting** (`CameraObserver::lens_vignetting`, `--lens-vignetting K1,K2,K3`, lensfun `pa` model with r = 1 at the half-diagonal): replaces cos^4; off by default; used for vv014 with the 18-55 VR at 55 mm f/5.6.
  - **vv014 at AOD 0.02:** darkest shade b* -16.8 becomes -14.3 (chroma), then -7.8 (with the lens); photo -2.5. Dark/sky ratio 0.137 becomes 0.122 (photo 0.087).
  - **Dive:** orbit check passes. The first version changed space grain by 1 code in 12% of space pixels; the factor is now held at 1 below display L* 2 (no population data there), and space is bit-identical on every Dive frame.
  - The 3 GPU tests in `tests/gpu.rs` fail on the pod on main too (no software Vulkan adapter): pod environment, not this change.
- 2026-12-12: camera-optics-0014 (agent-camera-optics-0014), cinematic look, for shots to post.
  - **`--look agx|cinematic`** (`CameraObserver::look`, `Look::AGX`, `Look::CINEMATIC`): AgX tone mapping (three.js / Filament fit of Blender's AgX, MIT; after felixpy/vitrine) of the unclipped sensor signal with the metered level as middle grey, then an ASC CDL grade in AgX space, then a TPDF dither of +-1 LSB. Replaces the response curve and shadow chroma; noise, exposure, white balance and vignetting are unchanged. Off by default; **never used in photo scoring**.
  - **Look off is byte-identical to main:** 8 of 8 observer hashes equal on llvmpipe (HDR ramp, every response, with and without lens vignetting and shadow chroma). The live headless still is not a usable identity test: main against itself differs in 86.5% of pixels by up to 4 codes (auto exposure timing).
  - **Grade, tuned offline** (`tools/co14_look_tune.py` inverts DoRF on a look-off frame; matches the live render to 0.1 L*): AgX alone drops frame chroma from 23.0 to 13.6 and L* std from 18.6 to 12.8. `CINEMATIC` = +1 stop, power 1.5, saturation 1.5: owner view at 15:00 C* 24.0 vs 22.9 and clouds shaded (p95 L* 68 vs 80); at 20:30 C* 27.0 vs 25.4. On vv014 it is flatter (L* std 13.1 vs 16.9) with grey clouds (p95 72 vs 85). A shorter white range (+4 to +5 stops) lifted the shadows on every view and was not adopted. Gallery 1200 to 1202.
  - **Cost:** +0.005 ms in `camera_optics.finish` at 1080p on the L40S.
  - **Circular polariser not built:** it needs the polarised part of each pixel's radiance (sky and in-scatter in front of terrain), which only atmosphere knows. Proposed as [ADR 0032](../../docs/decisions/0032-sky-polarisation-output-for-circular-polariser.md).
- 2026-12-12: camera-optics-0014-2 (agent-camera-optics-0014), cinematic clouds and white balance.
  - **Highlight shoulder** (`Look::highlight`, `optics.slang highlight_shoulder`): after AgX, display luminance moves towards white by smoothstep(1.5, 4 stops over grey, after the look's +1 stop). The hue is kept, and chroma is cut only where a channel would pass 1. Gate (cloud p95 L* within 3 of look-off; clouds = top 28% of rows, 25% on vv014, with look-off C* < 25) passes live: 96.6 vs 94.1 (15:00), 98.1 vs 96.6 (20:30), 88.5 vs 86.6 (vv014). Shadows unchanged (p5 13.1 / 3.3 / 30.2). 20:30 C* 26.9 (first version 27.0). Blender's Punchy grade failed the gate (cloud 82 / 84 / 77). Cost: clipped cloud tops lose some warmth (20:30 bright-cloud R/B 1.86 to 1.55).
  - **White balance in the look** (`Look::wb_adaptation`, `--look-wb A`, gains^A): a daylight preset (0) is only slightly warmer at 20:30 after the shoulder (R/B 1.62 vs 1.55, C* 27.6 vs 26.9), and puts a cream cast on midday cumulus (1.14 vs 1.00). The default stays 1. The scored default's AWB cannot be checked against our photos: none has the sun below 21 deg, and vv013/vv014 carry no EXIF white-balance tag. Needs golden-hour photos (hero set).
  - Cost: `camera_optics.finish` +0.007 ms p50 at 1080p on the L40S (0.0218 to 0.0290 ms). Look off is still byte-identical to main (observer hashes 8/8, llvmpipe). Gallery 1210 to 1213. `tools/valley-view-live` now lets a passed `--utc` replace its 15:00 default (stw takes the first occurrence of a flag); `--look` was already passed through.
- 2026-12-12: render-core-0013 (claude-agent-clouds15). `curve_at` reads `PHONE_CURVE` and `CAMERA_CURVE` through a select tree instead of runtime-indexed static const arrays (12 function-scope arrays before, 0 after). No measurable time change (camera_optics group 0.098 ms); the image is bit-identical. The GPU tests (`tests/gpu.rs`) need the llvmpipe software adapter, which the pod does not have, so they were not run.


### 2026-12-12, celestial-0011, visible lunar flux

See ADR 0048. STW_NO_DISC_GLARE=1 disables the app connection for
comparison. At one degree from the Moon, matched 26° field and 50
warm frames, 8-bit gray went from 85.7 to 190.8 for the eye and
27.9 to 46.6 on a camera. A tripod needs longer meter settling.
Trial 03 uses 320 frames, scene white balance and --shutter-max 12.
The cloudy ridge uses the fallback 2012-06-25T18 snapshot.

### 2026-12-13. Finite aperture ground inspection

ADR 0060 proposes an optional depth read via CameraOptics::with_depth.
The launcher enables Auto depth for the winter walk. All sharp retains
the previously available lens path. With the same low view in 101 and 102,
the upper patch lost 29 percent of fine contrast, the centre lost 9 percent.
These are image statistics, not a lens calibration. The original five
software Vulkan observer tests passed with Mesa on the desktop after
the L40S image had no fallback adapter. The new path ran live on L40S.

### 2026-12-13 | Dark-adapted point response (celestial-0012)

Trial 04 split each blur axis independently and introduced cross-shaped
streaks. In 05 the eye reserves up to 22% of high-luminance samples
before the first blur, then restores that same signal once after both
axes. This is a display heuristic, not a measured retinal PSF. Camera
mode keeps its existing sensor and blur. The upper 430 rows of the
1280 by 720 moonless JPEG peaked at 92 in 03, 149 in 04 and 129 in 05.
The sky background also changed in 05. See proposed ADR 0063.
<<<<<<< HEAD
- 2026-12-12: camera-optics-0015 (agent-camera-optics-0015), "realistic but not like a photo": the camera's photo signature, measured and on by default, plus `--look photo`.
  - **What was on before.** Valley View profile (`--stand`): DoRF response, AWB, deep-shadow chroma, white per-channel shot and read noise (30,000 e- full well at ISO 100, 3 e- read), no lens blur, no vignetting, no CA, no glare. TAA on live, off in headless bench stills.
  - **Measured** (`tools/photo_pairs.py`: vv009, vv001, vv014 against live renders at their poses, `--warm 400`, render exposure matched on the sky band per ADR 0035 amendment 1; sky, ridge and mountain-region pixels only):
    - Ridgeline edges: photos 10-90% in 2.8 px (vv009, 1920 px wide) and 5.1 px (vv001 at its native 2816; 3.5 px at 1920) against 1.4 px in the render (aliased step). Hazy ridges (vv009, vv014 renders) give no usable edge.
    - Sky noise: photos 0.56 to 0.71 codes, 0.22 to 0.32 of it in chroma, high band 1.6 to 2.8 stops under the mid band (JPEG noise reduction). Render: 1.2 to 1.3 codes, 0.9 in chroma, white.
    - Lateral CA: 0 within 0.3 px at the corner on vv001, vv003, vv005, vv009 and vv014 (the estimator recovers a synthetic 1.5 px): the cameras correct it in the JPEG.
    - Vignetting, log(photo / render) on shared sky: -0.36 r^2 (vv009), -0.08 (vv001), -0.48 (vv014).
    - Veiling glare (edge tail, shadow lift near the sky): not separable from scene haze on these views. Tone: renders are not darker than photos in shade at matched exposure (region Y p5 0.165 vs 0.191, 0.167 vs 0.158, 0.027 vs 0.016).
  - **Ranked** (`tools/photo_signature.py`, 16 tile statistics, logistic regression, 25 photos vs 9 renders, leave one image out: 94% image accuracy). Mean photo probability of render tiles after a numpy model of each camera effect (classifier trained on the clean renders): base 0.08; JPEG q90 4:2:0 0.97; lens MTF sigma 0.9 px 0.72 (0.6 px: 0.43); chroma PSF 1.5 px 0.53; processed noise 0.09 (white noise 0.01, worse); lateral CA 1 px 0.07; glare 2% 0.08; vignetting 0.08. The strongest single statistics: chroma noise share and chroma softness (camera JPEG engine), then 8x8 blockiness, edge steepness, noise level.
  - **Built** (`PhotoCamera::MEASURED`, on for every camera observer; each its own flag; `--clean-camera` all off):
    - lens PSF core, Gaussian sigma 1.0 px (`--lens-psf`), from the edge widths in quadrature (off by default since the 2026-12-24 merge, lead decision);
    - chroma PSF 1.5 px (`--chroma-psf`): luma keeps the lens, colour takes a wider Gaussian (demosaic, 4:2:0);
    - processed noise (`--noise-nr B`): demosaic 5-tap cross, then chroma noise reduction keeping 0.15 of the chroma part;
    - residual lens falloff 1 - 0.25 r^2 (`--lens-falloff`), lensfun `pa`, r = 1 at the half-diagonal. A first cos^6 fit (exponent from the narrow photo views) put 3 stops into the owner view's corners and was replaced;
    - available, off by default: lateral CA (`--lateral-ca R,B`, per-channel radial resampling in `observe`), veiling glare (`--glare G`: 32-px grid, glare spread (d^2 + r0^2)^-1.25, energy kept), in-camera sharpening (`--sharpen A`), radial distortion (look only).
  - **Results** (live engine, L40S): photo probability under the classifier trained on photos vs main renders (sky and ranges only, foregrounds such as vv001's ballast excluded): **0.27 -> 0.82** mean over 5 renders (rendered with the first cos^6 falloff; falloff does not move this classifier: 0.08 with and without). Retrained on the new renders it still separates them (LOIO 0.967 -> 0.933): JPEG/demosaic statistics alone still give 0.97 (no 8x8 grid in our frames), and content differs. Sky noise 0.71 to 0.82 codes, chroma share 0.38 to 0.44, slope -2.2 to -1.7. NIQE and BRISQUE (pyiqa) disagree: NIQE worsens on 4 of 5 frames (3.3 to 6.7 before, 4.4 to 6.3 after; photos 1.9 to 2.9), as it rewards sharpness; BRISQUE is mixed.
  - **Scoring stays camera-neutral:** `bench/mountains/render.sh` passes `--clean-camera` unless given `--photo-camera`. The clean camera writes the same observer parameters as before (unit test `clean_camera_params_are_unchanged`); headless stills of the same build differ run to run in the foreground grass only.
  - **`--look photo`** (`Look::PHOTO`, for shots to post, never scored), from the ingredients of github.com/Leonxlnx/watershed `post.frag`: physical parts are the cinematic look's AgX and shoulder, 6% extra veiling glare from the lens glare passes in place of a 7-level bloom, a wide-open lens's falloff 1 - 0.29 r^2 (watershed's 1 - 0.58 r^2 in its units) and barrel distortion k1 -0.0085; grade choices are a split tone (shadow blue lift, warm highlights, watershed's amounts), saturation x1.05 and 1-px clarity 0.14. Available in `tools/valley-view-live --look photo`.
  - **Cost** (Dive frames 3400-3800, 1080p, exclusive lock, L40S 2,520 MHz): camera_optics p50 0.093 ms clean, 0.179 default, 0.238 with `--look photo` (glare passes 0.023 ms after moving to one 64-thread workgroup per texel; one thread per texel took 0.13). Inside the 0.4 ms slice.
  - **Dive:** `orbit_shots_check.py` passes with the signature on and with `--clean-camera` (L40S, frames 0 to 3600). Frames are brighter with the signature on: mean luminance 0.46 / 0.44 / 0.42 / 0.39 against 0.35 / 0.34 / 0.32 / 0.30 at frames 1200 to 3600. The Dive camera had cos^4 falloff at a wide field of view, and the residual falloff replaces it. Space stays black (mean code 0.35 to 0.38, grain 0.7 to 0.8% of space pixels).
  - **Not built, next:** a JPEG round trip (8x8 DCT at the camera's quality, 4:2:0): the largest remaining classifier cue (0.97 in simulation), invisible at q90 to the eye, about one more pass. Sharpening halos were not measured. The DoRF toe question (clouds agent): DoRF matches the 35-camera raw.pixls.us population's own JPEGs within 1 code down to 5 stops under the meter (3.3 stops under: 14.6 vs 15.3 of 255), so no change.
- 2026-12-24: camera-optics-0016 (swarm-camera), the viewing camera (ADR 0116, Proposed). Scoring is unchanged: `--clean-camera` keeps DoRF, the frame meter and a neutral white balance.
  - **Curve and colour** (`CameraResponse::CameraMedian`, refitted by `tools/camera_fit.py`; now the `apps/stw` default): the median of 92 daylight raw files against their own cameras' JPEGs, plus chroma by hue (green 0.84, sky blue 1.13 of the bare curve). On 50 held-out scenes at the metered exposure it is closer than DoRF in colour only (dE of a*b* 2.78 against 3.92; total dE 9.76 against 9.59). With each scene at its best exposure, a scoring added after that result, total dE is 3.46 against 4.63.
  - **Line scenes up in exposure before taking a median curve.** Without it scenes a stop apart blur the shoulder: 226 instead of 244 of 255 at 3 stops over the meter. That version made sunlit cloud light grey and lost two of three blind reviews.
  - **Exposure follows the light** (`exposure.rs` `incident_luminance`, `steady_metered`; `--meter light|frame`): the mean light under the current cloud cover sets it; a brighter frame moves it by 0.4 of the difference, a darker one by 0.8. The first version ignored cloud and followed 0.4 both ways: it needed a +0.33 stop constant and showed shaded ground at median code 77 against 117 before. Now no constant, and 89: still darker than the frame meter shows it. Still poses only, no walk or flight measured.
  - **Is cloud shade crushed? Mostly no** (`tools/cumulus_exposure.py` and hand boxes on 8 photos of land under cumulus). Real cameras show shaded sage and grass at median code 47 to 70 and dark hills and treelines at 23 to 33. Cloud to shaded vegetation is 2.35 to 3.45 stops there, 3.0 to 3.6 here. The toe matches 92 cameras, so it stays.
  - **Sun ring fixed:** the chroma PSF of 0015 added a colour difference that went negative beside the Sun's disc and drew a yellow ring. It now blurs colour ratios.
  - `ExposureProgram::compensation_ev` had the opposite sign to its doc: positive is now brighter.
  - **Belongs to the scene, not the camera:** mustard grass (rendered R/G 1.08 to 1.14 at noon against 1.40 to 1.50 measured for cured grass), emerald gullies, lifted blue darks on vv014 (DoRF's and the refit's toe both match the cameras).
- 2026-12-24: camera-optics-0017 (swarm-camera, second shift), exposure constants from the raw files instead of from taste.
  - **Measured** (`tools/exposure_follow.py`, 92 daylight raws with EXIF against their own JPEGs): the reading a camera develops at moves with the frame's average by **0.75** (Theil-Sen, bootstrap 90% 0.68 to 0.80; 0.76 for frames over EV100 13, 0.66 under it). Where the frame reads EV100 14.4, this engine's clear noon light, the JPEGs sit **+0.33 stop** over the median curve (44 sunlit scenes, 0.21 to 0.48; all 92: +0.38, 0.24 to 0.52).
  - So +0.33 stays, now as a measurement. The follow shares 0.4 (bright frames) and 0.8 (dark frames) were wrong for bright frames: 0.4 is what overexposed hazy and pale views. One share, 0.75, both ways (`STEADY_FOLLOW`).
  - Limit: the files do not say what light fell on the scene, so 0.75 contains following the light as well: an upper bound for following the view.
  - `--wb-keep` default 0.5 dropped to 0: the pairs hold balanced raws and no true light colour, so it cannot be derived from them. (Set to 0.7 from a blind trial in 0018, below.)
  - **Pictures** (old `--clean-camera` against new, one build, 05907c91): blind reviews of all ten views: 4 for the new camera (owner-lowsun moderately; valley-trees, snow, olympus-air narrowly), 6 for the old (vv001 clearly; vv009, vv014, owner, owner-ground, blanche by smaller margins). So the default stays the old look (`VIEWING_CAMERA` false, `--photo-camera` for the new one).
  - **Why it loses is not brightness.** Mountain medians are near the photos now (vv001 127 photo, 119 old, 132 new; vv009 132, 116, 128; vv014 rock 167, 166, 166), and the whole frame's level (0.18 to 0.23) is nearer to 32 real landscape photos (quartiles 0.21 to 0.27) than the old one (0.14 to 0.17). The range inside the frame is too small: vv001 has 1.4 to 1.8 stops from p10 to p90, its photo 2.6. The old camera hides that by being darker and 10% steeper than real cameras.
  - **No steeper curve for haze:** in 80 raw and JPEG pairs the flattest scenes get 50 codes per stop, the median scene 48 (`tools/contrast_by_range.py`). The missing range belongs to haze and shade light, not to the camera. Look again after those lanes land.
- 2026-12-25: camera-optics-0017, checks after the ten views (`--photo-camera`, RTX 4090, one build).
  - Slow turn at home, 216 degrees in 14.4 s, level: exposure swings 0.20 stop (old camera 0.26), at most 0.04 stop a second. Looking up or down was not tested.
  - Dusk, sun near -2 degrees: no jump, a little more grain than the old camera.
  - The scene writes single NaN pixels at skylines, and the lens blur spread each into an 11 by 11 black square. `expose_pixel` now sets a NaN pixel to black before the blur: 121 black pixels became 1. The source of the NaN is not found, and the GPU tests were not rerun after this change.

- 2026-12-25: camera-optics-0018 (swarm-camera), automatic white balance keeps part of the light's colour (`apps/stw --wb-keep`, default 0.7). Exposure and tone curve unchanged.
  - **Why:** the balance neutralised the light completely. At blanche-golden (sun 4.9 deg) it multiplies blue by 1.37, which turns shaded slopes navy and takes the evening gold away (light-07, `live/light-07-navy-shade-cause.jpg`).
  - **What:** gains = daylight^keep x neutral^(1 - keep), daylight = a level card at clear noon (0.892, 1, 1.092). 0 is the old behaviour, 1 a camera's daylight setting. Noon hardly changes.
  - **Where 0.7 comes from:** a blind critic of lane light wanted Blanche's shade "about half way" between no correction and the full one; 0.7 gives a blue gain of 1.17, the geometric half of 1.37. One view, one critic. It is not a camera measurement: the 92 raw files of 0016 are stored already balanced, without the true colour of the light.
  - Photo scores after this commit differ slightly from earlier ones at low sun; `--wb-keep 0` reproduces the old camera.
=======

### 2026-12-25 | Contract tests on the shader's own text (hold-camera)

See "Contract tests" under Metrics. Found on the way, both waiting as ignored tests: the shadow chroma factor steps from 1 to 0.72 at L* 2, so a channel of a dark strong colour falls 1 to 2.6 codes while the scene gets brighter; `ExposureProgram::handheld()` ends at 16,000 cd/m^2, 0.84 stop short of fresh snow in full sun. Navy shade at Blanche (gains 0.765 and 1.369): grey rock two stops under the meter has C* 4.2 without white balance and 14.0 with it; the limit from the blind review is 9.1.
>>>>>>> swarm/hold-camera
