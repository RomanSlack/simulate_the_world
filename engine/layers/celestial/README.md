# Layer: Sun, Moon and stars (`celestial`)

**Maturity:** M1 (Specced). Code in `src/`: Sun and Moon ephemeris from series fitted to JPL DE440 (`celestial-0002`, `celestial-0003`, refit `celestial-0009`), solar spectrum (`celestial-0004`), stars (`celestial-0005`), validated against JPL Horizons and ERFA; GPU pass `celestial.sky` (`celestial-0007`), ready for `apps/stw` (M2 once wired in there; integration note in the 0007 log entry).
**Bands:** all (B0 to B6)
**Depends on:** `core-coords` (`SimTime`, the ECEF world frame, camera position), `planet-shape` (WGS84 geodetic observer, east-north-up basis), `atmosphere` (shader functions `transmittance_to_top`, and pressure and temperature at the camera for refraction), `render-core` (frame graph, `color.hdr`, `vis.depth`, `frame.uniforms` with `pre_exposure`), `data-pipeline` (star catalogues, solar spectrum, Moon maps under `$STW_DATA`)
**Depended on by:** `atmosphere` (Sun direction and top-of-atmosphere irradiance, later the Moon), `lighting-gi` (Sun and Moon direction, angular radius for penumbrae, irradiance), `clouds` (same), `water-lakes` and `ocean` (sun glint uses the disc radiance), `materials` (specular highlights of a finite disc at B5), `camera-optics` (scene luminance from daylight to a moonless night), `flight-camera` and `bench` (a path names a UTC instant; this layer turns it into a sky), `data-pipeline` (offline insolation must use the same ephemeris)

## Purpose

Where the Sun, Moon, planets and stars are at any simulation time, seen from any point, and how much light each sends: direction, angular size, phase, spectrum, and radiance at the top of the atmosphere, in absolute units so one exposure system works from noon to a moonless night. It also draws them (discs, stars, the Milky Way) into sky pixels. It is **not** responsible for scattering or extinction in the air (`atmosphere`: this layer multiplies by the atmosphere's transmittance, never computes it), clouds (`clouds`), how light lands on surfaces and shadows (`lighting-gi`), exposure, tone mapping, glare and night vision (`camera-optics`), or the time scale itself (`core-coords` owns `SimTime`; this layer owns UT1, Earth rotation and everything astronomical).

## What reality looks like

### The Sun

| Quantity | Value | Source |
|---|---|---|
| Total solar irradiance at 1 au | 1,360.8 +/- 0.5 W/m^2; solar-cycle variation about 0.1% peak to peak | Kopp and Lean 2011, GRL 38, L01706 |
| Earth-Sun distance | 0.98329 au (early January) to 1.01671 au (early July) | JPL DE440; Horizons |
| Irradiance over the year | 1,407 W/m^2 (perihelion) to 1,316 W/m^2 (aphelion), 6.9% swing | inverse square, computed |
| Radius; angular diameter | 695,700 km (IAU 2015 Resolution B3); 32.52' at perihelion, 31.97' at 1 au, 31.45' at aphelion | computed; this crate reports 32.50' on 2025-12-21 and 31.465' on 2026-06-21 |
| Disc solid angle; mean radiance at 1 au | 6.79 x 10^-5 sr; 2.00 x 10^7 W m^-2 sr^-1 (independent of distance) | computed from the two rows above |
| Mean disc luminance outside the atmosphere | about 1.97 x 10^9 cd/m^2 (solar illuminance constant 133.8 klx over 6.79 x 10^-5 sr). This crate: 134.6 klx from the TSIS-1 spectrum (+0.6%), mean 1.98 x 10^9, centre 2.46 x 10^9 cd/m^2 | Darula, Kittler and Gueymard 2005, Solar Energy 79, 559 (illuminance constant); arithmetic; celestial-0004 |
| Limb darkening | the limb is much darker and redder than the centre. Disc mean over centre (F/I): 0.760 at 445 nm, 0.800 at 542 nm, 0.829 at 641 nm. At mu = 0.1 (r/R = 0.995) the intensity is 28% of the centre at 445 nm, 38% at 542 nm, 45% at 641 nm. In Rec.709 the green-channel centre luminance is 1.24x the disc mean | Neckel and Labs 1994, Sol. Phys. 153, 91, Table I (fifth-order polynomials at 30 wavelengths, 303 to 1,099 nm), used verbatim in `src/solar.rs`; channel numbers computed by this crate (celestial-0004) |
| Spectrum outside the atmosphere | effective temperature 5,772 K (IAU 2015 B3); measured spectrum with Fraunhofer lines, 0.3% uncertainty class (460 to 2,365 nm). The HSRS Extension (115 nm to 200 um) integrates to 1,361.49 W/m^2, 0.05% above Kopp and Lean's TSI (the TIM instruments' scales differ by that much). Linear Rec.709 at 1 au: [213.2, 193.3, 187.7] W/m^2 | TSIS-1 Hybrid Solar Reference Spectrum v2 and its Extension, Coddington et al. 2021, GRL 48, e2020GL091709; LASP LISIRD `tsis1_hsrs_binned_fs` |
| Peak elevation at Twin Peaks (40.659 N) | 25.90 deg (December solstice), 49.42 deg (March equinox), 72.78 deg (June solstice); solar noon about 12:24 to 12:34 MST | this crate, matching Horizons (gallery 190) |

### The Moon

| Quantity | Value | Source |
|---|---|---|
| Radius; distance | 1,737.4 km (IAU WGCCRE); 356,400 to 406,700 km between centres | Archinal et al. 2018, Celest. Mech. Dyn. Astron. 130:22; extremes of JPL DE440 |
| Angular diameter | 33.5' (closest perigee) to 29.4' (farthest apogee) seen from Earth's centre; up to 1.7% larger when overhead (topocentric) | computed |
| Horizontal parallax | 53.9' to 61.5': topocentric and geocentric directions differ by up to two Moon diameters, so the Moon's direction must come from the observer's position. From 10,000 km altitude (B0) the shift reaches 2.4 deg | computed |
| Brightness | full Moon V = -12.74 at mean distance; illuminance about 0.32 lx outside the atmosphere; quarter Moon about 1/10 of full (opposition surge), not 1/2 | Allen's Astrophysical Quantities (4th ed., 2000); arithmetic with E(V = 0) = 2.54 x 10^-6 lx |
| Mean disc luminance at full Moon | about 4,900 cd/m^2 outside the atmosphere (computed: 0.32 lx over 6.42 x 10^-5 sr). Commonly quoted ground values near 2,500 cd/m^2 include extinction and a non-zero phase angle (UNVERIFIED) | arithmetic |
| Albedo | geometric albedo 0.12 (V); dark maria and bright highlands differ by about 2x | Allen 2000; LROC WAC normalized albedo, Sato et al. 2014, JGR Planets 119 |
| Photometric standard | ROLO model: disc-integrated lunar irradiance vs phase and libration, about 1% relative precision | Kieffer and Stone 2005, AJ 129, 2887 |
| Libration | about +/-7.9 deg in longitude, +/-6.7 deg in latitude; 59% of the surface is visible over time | standard; orientation model IAU WGCCRE (Archinal et al. 2018) |
| Earthshine | Earth's apparent albedo 0.297; the dark side of a crescent Moon is lit about 30x more strongly than full moonlight lights Earth (Earth's disc has 13.4x the Moon's solid angle and about 2.5x its albedo), so earthshine is about 10^-4 of the sunlit surface's brightness | Goode et al. 2001, GRL 28, 1671; ratio computed |
| Apparent motion | about 0.55 arcsec per second against the stars, one diameter per hour | JPL DE440 |

### Stars, planets and the night sky

| Quantity | Value | Source |
|---|---|---|
| Brightest star | Sirius, V = -1.46 (irradiance about 9.7 x 10^-6 lx) | Hipparcos |
| Stars visible to the eye at a pristine site | about 9,100 to V = 6.5 over the whole sky; the limit at an ideal site is V 6.5 to 7. The Natural Present world (ADR 0004) has no light pollution, so Twin Peaks at night is an ideal site | Yale Bright Star Catalogue (9,110 entries) |
| Catalogues | Hipparcos 118,218 stars, complete to V about 7.3, milliarcsecond astrometry; Tycho-2 2.54 million stars, 99% complete to V about 11.0; Gaia DR3 1.81 billion sources, G about 3 to 21 | ESA 1997 and van Leeuwen 2007; Hog et al. 2000, A&A 355, L27; Gaia Collaboration 2023, A&A 674, A1 |
| Star colours | B-V from about -0.3 (hot, blue-white) to +2 (cool, red); the eye sees colour only in the brightest stars (rods at scotopic levels, `camera-optics`) | Hipparcos B-V |
| Natural night sky at the zenith (dark site, moonless) | about 22.0 V mag/arcsec^2, which is about 1.7 x 10^-4 cd/m^2. Components: airglow (largest and variable), zodiacal light, integrated starlight, diffuse galactic light | Leinert et al. 1998, A&AS 127, 1; conversion 10.8 x 10^4 x 10^(-0.4 m) cd/m^2 |
| The Milky Way | integrated light of stars too faint to resolve, cut by dust lanes. Pioneer 10 (stars fainter than V 6.5): about 30 S10 at the galactic poles, 296 S10 averaged along b = 0 (10 times the poles), up to 700 in Carina. 1 S10 is one V = 10 star per square degree, 27.78 V mag/arcsec^2. Integrated starlight on a horizontal surface, top of the atmosphere, Twin Peaks, from the engine's data: 2.6 x 10^-4 lx | Leinert et al. 1998 Tables 34 to 36; engine `celestial-sky render` |
| Ground illuminance on a clear moonless night | of order 10^-3 lx, eight orders of magnitude below daylight (about 10^5 lx) | order of magnitude, UNVERIFIED |
| Planets | Venus to about V -4.6, Jupiter -2.9, Mars to -2.9 at a perihelic opposition, Mercury to about -2.5, Saturn about 0 to +1. Venus casts visible shadows on a dark site | Mallama and Hilton 2018, Astronomy and Computing 25, 10 |

### Time and Earth rotation

| Quantity | Value | Source |
|---|---|---|
| TT - UTC | 69.184 s since 2017-01-01 (32.184 s + 37 leap seconds) | IERS Bulletin C; Horizons reports TDB-UT = 69.184 s in 2026 |
| UT1 - UTC | kept within 0.9 s; +0.077 s (2025-12-21), +0.058 s (2026-03-20), +0.012 s (2026-06-21) | IERS finals2000A |
| Effect of UT1 error | 1 s of error rotates the sky by 15 arcsec in hour angle | Earth rotation rate |
| Sidereal day | 86,164.09 s | IERS Conventions 2010 |

### How accurate does it need to be?

At 1920 x 1080 with a 60 deg vertical field of view, one pixel is 200 arcsec; through a 1 deg telephoto it is 3.3 arcsec. A 1 arcmin error in the Sun's direction moves the shadow tip of a 14 m fir by about 4 mm. So the visual requirement is roughly 10 arcsec for the Moon (telephoto shots) and far looser for lighting. The targets below are tighter (1 arcsec for the Sun) because they cost nothing at runtime and they make the reference test sensitive: a transcription error in a coefficient table shows up as arcminutes, not as a subtle look.

## Representation per scale band

Nothing in the sky changes representation with camera distance to the surface: the Sun is the same object from orbit and from a leaf. What changes per band is the medium between the camera and the sky, and which outputs matter.

| Band | What celestial does here | Representation | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Camera above the atmosphere: Sun disc and stars with no extinction above the limb, occluded by the planet; terminator from the Sun direction; Moon direction from the camera position (parallax up to 2.4 deg at 10,000 km) | Analytic limb-darkened discs; star point splats; Milky Way cube map; Moon disc shaded from albedo and topography maps | Crossing 100 km: transmittance along the view ray becomes non-trivial. No switch: the same `transmittance_to_top` multiplies sky objects in every band, so continuity is the atmosphere's `lut_switch_delta` metric |
| B1 to B3 (200 km to 100 m) | Inside the atmosphere: discs and stars attenuated by the atmosphere's transmittance; refraction near the horizon (the Sun rises flattened, lifted by about 35 arcmin); stars vanish into the day sky by radiance alone, not by a switch | same, plus refraction applied to sky objects | none |
| B4 (100 m to 1 m) | Mostly a light source: direction, angular radius (penumbrae), irradiance for `lighting-gi`; sky objects visible only when the camera looks up or in reflections (lakes) | same outputs; draw pass costs nothing when no sky pixel is on screen | none |
| B5 (1 m to 1 mm) | Finite disc matters: a dew drop or a waxy cuticle reflects a 0.53 deg Sun disc, not a point; a 1 mm hair 1 cm above a leaf casts a 93 um penumbra | `sun_disc_radiance(mu)` for `materials` specular, angular radius for `lighting-gi` | none |
| B6 (1 mm to 10 um) | Light source only (unless `camera-optics` simulates transmitted microscope light) | direction and irradiance | terminal |

## Inputs

- `core-coords`: `SimTime` (i64 microseconds since J2000.0 TT). **Until task `core-coords-0006` lands, this crate defines `Tt(i64)` with the identical representation**; the planned switch is a `From<SimTime>` (or re-export) with no change in meaning. World positions as f64 ECEF metres.
- Earth orientation: `delta_t = TT - UT1`. Default: leap-second table with UT1 = UTC (error at most 13.5 arcsec in hour angle, measured 1.2 arcsec in 2026); bench and data-accuracy runs pass the measured IERS UT1-UTC.
- `planet-shape`: WGS84 geodetic conversion and east-north-up basis (observer azimuth and elevation).
- `atmosphere`: shader function `transmittance_to_top(height, cos_zenith)`; pressure and temperature at the camera for refraction (constant standard atmosphere scaled to camera height until `weather` exists).
- `render-core`: `color.hdr`, `vis.depth` (sky = depth 0 in reversed-Z), `frame.uniforms` (`pre_exposure`, camera rotation).
- `data-pipeline` (offline, `$STW_DATA`): solar spectrum, limb-darkening table, star catalogue extract, integrated-starlight map, Moon albedo and topography. See the dataset table below.

## Outputs (contract)

**Units and colour convention:** identical to `atmosphere`: radiance in W m^-2 sr^-1 and irradiance in W m^-2 per channel of linear Rec.709, from spectra integrated against the CIE 1931 2 deg colour matching functions; spectral functions also exposed for the offline reference renderer. Values written to `color.hdr` are multiplied by `pre_exposure`. All positions in the ECEF world frame (`core-coords`).

CPU (`stw-celestial`). **Implemented** in this slice (`celestial-0002`):

```rust
pub struct Tt(pub i64);                        // us since J2000.0 TT; From<SimTime> and back (celestial-0007), compute takes impl Into<Tt>
pub struct EarthOrientation { pub delta_t_s: f64 }          // TT - UT1
impl EarthOrientation { fn from_utc_offsets(tai_minus_utc, ut1_minus_utc) -> Self; fn assume_ut1_eq_utc(t) -> Self }
impl Tt { fn from_utc(y, mo, d, h, mi, s) -> Self; fn from_jd_utc(jd) -> Self; fn from_jd_tt(jd) -> Self }

pub struct BodyState {
    pub ra: f64, pub dec: f64,     // apparent, true equator and equinox of date, airless (rad)
    pub distance_m: f64,           // geocentric
    pub pos_ecef: DVec3,           // apparent geocentric position in the world frame (m)
}
pub struct SkyState { pub t: Tt, pub earth_orientation: EarthOrientation, pub gast: f64, pub sun: BodyState, pub moon: BodyState,
                      pub sun_irradiance_toa: [f32; 3] }   // W/m^2 per Rec.709 channel at the geocentric distance (celestial-0004)
impl SkyState {
    fn compute(t: Tt, eo: EarthOrientation) -> Result<Self, OutOfValidity>; // about 30 us, once per frame; Err outside ephemeris_validity() (1550 to 2650)
    fn sun_total_irradiance(&self) -> f64;                  // W/m^2, all wavelengths, distance-scaled
    fn sun_dir_from(&self, p: DVec3) -> DVec3;              // unit, topocentric parallax exact
    fn moon_dir_from(&self, p: DVec3) -> DVec3;
    fn sun_angular_radius(&self, p: DVec3) -> f64;          // rad
    fn moon_angular_radius(&self, p: DVec3) -> f64;
    fn moon_phase(&self, p: DVec3) -> (f64, f64);           // (phase angle rad, illuminated fraction)
}
pub fn az_el(lat: f64, lon: f64, observer: DVec3, target: DVec3) -> (f64, f64); // geometric
```

Positions rather than directions are published on purpose: the direction from any point (the camera at 10,000 km, a leaf, a cloud voxel) is `normalize(pos_ecef - p)`, which carries the Moon's parallax exactly and the Sun's 8.8 arcsec parallax for free.

**Ephemeris method (`celestial-0009`).** The Sun and Moon come from series fitted to JPL DE440 (public domain) by `tools/fit_de440.py`; every amplitude, phase and term choice in the generated `src/de440_series.rs` comes from DE440. Each body is three coordinates (longitude, latitude, distance) of its geocentric position in a fixed J2000 ecliptic frame (ICRS rotated by the IAU 2006 J2000 obliquity), each a polynomial plus Poisson series `S0 + T S1 + T^2 S2` of `A sin(p0 + p1 T + p2 T^2 + p3 T^3)`. Terms are chosen greedily by frequency analysis of the DE440 residual: Blackman-Harris windowed FFT peaks, each scored by the residual energy it explains among three kinds of candidate (the next Poisson power of an argument already in the basis, an integer combination of the Delaunay arguments and the Moon's mean longitude with IERS 2010 argument polynomials, or a free frequency), simplest candidate within 5% of the best; then a least-squares refit, repeated; then pruning of the smallest terms against an error target. Apparent place for both bodies is `x - tau dx/dt` (light time; for the Sun this also carries annual aberration, because `-dS/dt` is the Earth's heliocentric velocity), then the stars' ICRS-to-date rotation (IAU 2006 precession, IAU 1980 nutation). The Earth's velocity for stellar aberration is `-dS/dt` from the same Sun series. Validity is the fit span, 1550 to 2650 (see Metrics; lead decision 2026-12-11); outside it the error grows to tens of arcseconds within a century, so `SkyState::compute` returns `Err(OutOfValidity)` there instead of extrapolating (`ephemeris_validity()` gives the exact instants, test `out_of_validity_is_an_error`). The span is emitted by the generator from the fit spans (`VALID_JD`). `tools/regen_de440.sh TAG check` refits all six coordinates from DE440 and fails unless the result is byte-identical to the committed table; `fit_de440.py write --tag TAG --check` does the same from saved fits in seconds.

**Implemented** in `celestial-0004` (modules `solar` and `spectral`):

```rust
pub fn sun_spectral_irradiance(lambda_nm: f64) -> f64;      // W m^-2 nm^-1 at 1 au, TSIS-1 HSRS 1 nm bins (reference path)
pub fn sun_disc_radiance(mu: f32) -> [f32; 3];               // W m^-2 sr^-1 per channel, limb-darkened; disc integral == irradiance
solar::sun_disc() -> &SunDisc { irradiance_1au: [f64; 3], radiance_coeffs: [[f64; 6]; 3] } // per-channel polynomial in mu, for celestial.uniforms
solar::sun_spectral_radiance(lambda_nm, mu) -> f64;          // spectral disc radiance (reference path)
solar::disc_mu(theta, angular_radius) -> Option<f64>;        // mu of a line of sight theta from the disc centre
solar::limb_darkening(lambda_nm, mu), solar::TSI_1AU_W_M2, solar::NECKEL_LABS_1994
spectral::integrate_rec709(f) -> [f64; 3];                   // THE colour convention: CIE 1931 2 deg, 1 nm midpoint 360 to 830 nm, IEC 61966-2-1 matrix
spectral::{cie_1931_2deg, xyz_to_rec709, rec709_to_photometric, XYZ_TO_REC709, REC709_LUMA}
```

`atmosphere` should take its colour integration from `spectral` and its top-of-atmosphere sunlight from `sun_irradiance_toa` (atmosphere-0007), so both layers use one convention and one spectrum. Measured: the atmosphere reference's Kurucz spectrum (5 nm rectangle, 380 to 780 nm) gives [214.14, 192.60, 183.71] W/m^2 at 1 au against TSIS-1's [213.17, 193.30, 187.73]: red +0.46%, green -0.36%, blue -2.1%. The integration rule accounts for under 0.16% of that; the rest is the spectrum.

**Implemented** in `celestial-0005` (module `stars`; offline builder `tools/build_stars.py`):

```rust
SkyState { pub icrs_to_ecef: DMat3,            // IAU 2006 precession x IAU 1980 nutation x GAST (frame bias, polar motion ignored)
           pub aberration_ecef: DVec3 }         // Earth velocity / c (annual aberration)
SkyState::star_dir_ecef(icrs_unit) -> DVec3    // normalize(icrs_to_ecef * u + aberration_ecef); vs ERFA atco13 max 0.26 arcsec
stars::CatalogStar { id, source, ra, dec, epoch_jd, pm_ra_cosdec_mas, pm_dec_mas, parallax_mas, rv_kms, v, bv }
stars::parse_catalog(&[u8]) -> Result<Vec<CatalogStar>, String>   // $STW_DATA/derived/celestial/stars_v8_<profile>.bin, 72 B records
CatalogStar::radec_at(epoch_jd) / dir_at(epoch_jd)                // ERFA pmsafe/starpm port (BSD-3): space motion, light time
CatalogStar::irradiance_rec709() -> [f64; 3]                       // W/m^2 per channel at the top of the atmosphere
stars::star_irradiance_rec709(v, bv), colour_temperature(bv), synthetic_v_bv(spectrum)
stars::healpix_nest(order, dir) -> u64                             // Milky Way map lookup (order 8, ICRS)
```

Star photometry: a star of V and B-V is a blackbody whose synthetic B-V (Bessell 1990 passbands, photon counting) equals the catalogue value, scaled to the catalogue V. Zero points come from the Sun (TSIS-1 spectrum = V -26.76, B-V 0.653). Checks: Vega's CALSPEC spectrum gives V 0.027, B-V 0.005 (standard 0.03, 0.00); the blackbody shape errs by +3.1/-0.7/-4.9% (R/G/B) on the Sun and +4.2/+0.1/-3.5% on Vega, about 0.05 mag. V = 0 at solar colour is 2.66 x 10^-6 lx (Allen quotes 2.54 x 10^-6).

Milky Way data product (until the GPU cube map of celestial-0007): `$STW_DATA/derived/celestial/milky_way_hpx8_<profile>.f32`, HEALPix order 8 nested (786,432 pixels, 13.7 arcmin), ICRS, f32 RGB radiance in W m^-2 sr^-1, of all starlight fainter than the point cut. Research profile: Gaia DR3 sources with G >= 8 aggregated server-side (sum of G, BP, RP fluxes per pixel; 768 queries of one order-3 pixel each, because anonymous Gaia archive jobs stop at 60 s), converted with the Gaia DR3 Table 5.9 relations (G-V and BP-RP vs B-V) and the same colour table, plus a per-pixel correction for stars on the wrong side of the two cuts (V >= 8 but G < 8 are added from the catalogues).

**Implemented** in `celestial-0007` (modules `sky_pass`, `refraction`; shader `shaders/celestial_sky.slang`, compiled by `build.rs` with slangc like the atmosphere's):

```rust
SkyState::compute(t: impl Into<Tt>, eo)           // accepts core_coords::SimTime directly
SkyState::aberration_at(p) / star_dir_from(icrs, p) // annual + diurnal aberration at p; vs ERFA atco13 max 0.026 arcsec
refraction::{from_true, from_apparent, true_elevation, standard_scale}  // Saemundsson / Bennett, scaled by the 1976 standard atmosphere at the camera height
sky_pass::SkyData::{none(), load(dir, profile), default_dir()}         // star points + Milky Way map from $STW_DATA (never in git)
sky_pass::AtmosphereLink { layout, reads, bind_group }                 // the atmosphere's consumer bind group, injected by the app (Cargo cycle)
sky_pass::add_sky_pass(graph, gpu, &SkyData, AtmosphereLink) -> SharedCelestialState
sky_pass::CelestialFrame { sky: Option<SkyState>, camera_ecef, view_proj (camera-relative), pre_exposure, width, height }
sky_pass::moon_irradiance_interim(sky, p)        // Allen 2000 V(alpha) and B-V 0.92 until celestial-0006
```

One pass, `celestial.sky`, three draws into `color.hdr` (additive, alpha untouched): Sun and Moon discs (quads around each disc; Neckel-Labs limb darkening per channel, edge pixels 8 x 8 supersampled; Moon a uniform Lommel-Seeliger disc normalised to the interim irradiance), the Milky Way (full-screen triangle, cube 6 x 512^2 `Rgb9e5Ufloat` built from the HEALPix order 8 map with 2 x 2 subsamples, 6.3 MB), and stars (one 7 x 7 px quad per star, pixel-integrated Gaussian sigma 0.6 px, so the summed energy is exact; 32 B per star, 1.46 MB, rewritten when the epoch moves by a year). Every term is multiplied by the transmittance to space along the apparent direction (the atmosphere's LUT function through its published consumer bind group) and dropped where the ray hits the ground (`ground_hit_h`) or `vis.depth` is not sky. Stars are refracted true to apparent (Saemundsson), discs and the Milky Way apparent to true per pixel (Bennett, then 3 fixed-point steps of Saemundsson: the two agree to 0.005 arcmin), at the standard atmosphere's pressure and temperature at the camera height (scale 0.70 at Twin Peaks, about 0 above 100 km). Skip rules per frame on the CPU: stars when the brightest star's centre pixel would be under 10^-4 of display white (`points_visible`), the Milky Way likewise on its brightest texel (`milky_way_visible`); `Drawn` reports what was drawn. No separate `celestial.update` pass: the uniforms are written with `queue.write_buffer` in `celestial.sky`'s record, as the atmosphere does, which saves an empty pass and its two timestamps.

**Licence and profiles.** Star points (Hipparcos, Tycho-2) and the Milky Way (Gaia DR3) are CC BY-NC 3.0 IGO: research profile only, loaded at run time from `$STW_DATA/derived/celestial/*_research.*`. The open profile has no cleared star source yet (`celestial-0010` still open), so an open build calls `SkyData::none()` and draws the Sun and Moon only. Nothing star-derived is in git.

**Planned** (M2, task `celestial-0006` and later), added to `SkyState` without changing the fields above:

```rust
pub moon_irradiance_toa: [f32; 3],            // disc-integrated, phase and libration dependent (ROLO-checked)
pub moon_orientation: DQuat,                  // selenographic frame to ECEF (IAU WGCCRE)
pub earthshine_irradiance: [f32; 3],          // at the Moon, from Earth's phase and albedo 0.297
pub planets: [BodyState; 5],                  // Mercury to Saturn (needs a cleared ephemeris: DE440 refit, celestial-0009 method)
```

GPU resources (imported into the `render-core` graph by `add_sky_pass`, written by `celestial.sky`; no separate `celestial.update` pass):

| Resource | Format | Content | Updated |
|---|---|---|---|
| `celestial.uniforms` | uniform buffer, 432 B (`CelestialGpu`) | inverse and forward camera-relative view-projection, ICRS-to-ECEF rows, aberration at the camera, up and refraction scale, pixel size; Sun direction, radius, per-channel limb polynomial; Moon direction, radius, Sun direction at the Moon, Lommel-Seeliger constant; pre_exposure, clamp, counts | every frame |
| `celestial.stars` | storage buffer, 32 B per star (1.46 MB) | ICRS unit vector propagated to the simulation epoch (3 x f32), irradiance rgb (3 x f32); stars brighter than V = 8: 45,585 in the research extract (41,057 Hipparcos, 4,528 Tycho-2) | when the epoch moves by more than 1 year |
| `celestial.milky_way` | cube map 6 x 512^2 `Rgb9e5Ufloat` (10.5 arcmin per texel), 6.3 MB, values x 2^20 | radiance of all catalogue starlight fainter than the point-source cut, so nothing is counted twice | static per build |
| `celestial.moon_albedo`, `celestial.moon_relief` | 2D 1024 x 512 R16 each (0.35 deg per texel) | normal albedo and LOLA-derived normals; higher resolution streamed later for telephoto views | static |

Shader module `celestial` (Slang): `sun_disc_radiance(view_dir)`, `moon_radiance(view_dir)`, `sky_objects_radiance(view_dir)` (for reflections in water). Pass `celestial.sky`: writes top-of-atmosphere radiance of discs, planets, stars and the Milky Way into sky pixels of `color.hdr` (multiplied by `pre_exposure`).

**Compositing order (as built, `celestial-0007`):** `atmosphere.composite` sets sky pixels to the in-scattered sky (it multiplies them by zero, then adds), so `celestial.sky` registers after it and adds already-attenuated radiance: top-of-atmosphere radiance times the atmosphere's own LUT transmittance along the apparent direction. Clouds register after `celestial.sky` and attenuate it with their transmittance. No atmosphere change was needed (this settles open question 3). Both passes read-write `color.hdr`, so render-core orders them by registration order.

## Budgets

- **GPU time: 0.08 ms** at the worst point (a moonless night at Twin Peaks with the full star field, or the B0 orbit view with stars above the limb). Basis: about 40,000 point splats (S1b measured 10 to 15 million triangles in about 1 ms, so 40,000 sprites are about 0.01 ms), one cube-map fetch per sky pixel (2 million pixels x 8 B = 16 MB of reads, about 0.02 ms at 736 GB/s), two analytic discs. On daylight frames the star pass is skipped when the brightest star times `pre_exposure` is below 10^-4 of display white (it is physically present but invisible), saving most of the cost. The ARCHITECTURE.md section 6 table has no line for this layer; proposed: take 0.08 ms from the 0.3 ms headroom (leaving 0.22 ms). Needs owner acceptance. **Measured** (`celestial-0007`, L40S at 2,355 to 2,460 MHz, P0 in every sample, 1920 x 1080, `vis.depth` all sky): 0.046 ms p99 on night-sky-twin-peaks (45,585 stars and the Milky Way), 0.059 ms p99 on dive-orbit-to-valley at night (0.053 to 0.061 above 200 km, 0.030 below 100 km; cause of the step not isolated), 0.031 ms on the same path in daylight (Milky Way skipped). Not yet measured on the RTX 4070 SUPER.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450): 0.03 / 0.03 at eight Dive heights and in seven review views, all in daylight. The RTX 4070 SUPER has not been timed on this build.
- **CPU time: 0.05 ms per frame.** Measured 2026-12-11 after `celestial-0009`, main's and this branch's binaries interleaved at load average 10 on 16 threads (release build, best of 200 batches of 20 calls, `per_frame_cost`): `SkyState::compute` 12.04 us (main 10.81), of which the Moon series 6.87 us (ELP/MPP02 5.91) and the Sun series with rates 3.98 us (VSOP87D 3.61); about 11% more in total. At load 50 to 60 the same pair measured 26 to 31 us vs 27 to 29 us, so loaded-machine numbers are upper bounds. Star epoch propagation runs off the frame path.
- **VRAM: 20 MB** (as built: Milky Way cube 6.3 MB, stars 1.46 MB; Moon maps 2 MB later; uniforms negligible).
- **Disk:** under 1 GB of raw catalogue and map extracts in `$STW_DATA/raw/celestial/` (Hipparcos and Tycho-2 extracts, Gaia aggregate query results, TSIS-1 spectrum, LROC/LOLA reduced maps); engine tiles under 50 MB. Repo: ephemeris series fitted to DE440 (`src/de440_series.rs`, 158 KB of generated Rust, 1,665 terms) and Horizons test fixtures (125 KB). DE440 itself (120 MB) stays in `$STW_DATA/raw/celestial/jpl_de440/`.

## Metrics

The data-accuracy tests against JPL Horizons are the primary metrics. Reference: Horizons observer tables, ephemeris DE441 (Park et al. 2021, AJ 161:105; lunar laser ranging fits the Moon to centimetres, so its error is negligible here), airless apparent places, fetched by `tools/fetch_horizons.py` into `tests/fixtures/`.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `celestial.sun_pos_err_arcsec` (data accuracy): max angular error of the geocentric apparent RA/Dec vs Horizons | `tests/horizons.rs`, 501 instants 1950 to 2050 (73.04-day step) | <= 1.0 arcsec | **max 0.095, RMS 0.044** (2026-12-11, DE440 fit; was 0.132 with VSOP87D). Distance max 20.4 km |
| `celestial.moon_pos_err_arcsec` (data accuracy): same for the Moon | same | <= 1 arcsec (`celestial-0003`) | **max 0.522, RMS 0.146** (2026-12-11, DE440 fit `celestial-0009`; ELP/MPP02 was 0.602, Meeus ch. 47 9.82). Distance vs Horizons' light-time range: max 0.33 km (target 1 km). Validity: vs DE440 itself max 0.74 arcsec over 1900 to 2100 and under 0.93 in every 50-year bin 1550 to 2600 (1.17 in 2600 to 2650); outside DE440 vs Horizons DE441: 4.9 arcsec in 1500 to 1550, 4.8 in 2650 to 2700, tens beyond (Sun: 0.03 over 1900 to 2100, under 0.06 over 1550 to 2650, 4 to 8 just outside). The old "46.8 km" compared a geocentric distance with Horizons' `delta`, which includes the Earth's motion during the light time (up to 38 km) |
| `celestial.topo_altaz_err_arcsec` (data accuracy): azimuth/elevation at Twin Peaks with measured UT1 | `tests/horizons.rs`, every 10 min on 2025-12-21, 2026-03-20, 2026-06-21 (435 samples per body) | Sun <= 1, Moon <= 1.5 arcsec | **Sun max 0.509 (RMS 0.290); Moon max 0.653 (RMS 0.343)** (2026-12-11, DE440 fit; with VSOP87D/ELP: Sun 0.44, Moon 0.605; Meeus: Moon 5.13); with UT1 = UTC assumed, Sun max 1.13. The Sun got worse here while its geocentric error improved; cause not isolated |
| `celestial.solar_irradiance_err` (physics): disc-integrated, distance-scaled Sun irradiance vs TSI 1,360.8 W/m^2 x (1 au / r)^2, and RGB channels vs direct spectral integration | `tests/solar.rs` | <= 0.1% | **0.051%** (spectrum total vs TSI); disc integral of `sun_disc_radiance` vs channel irradiance max 0.0023% at 0.983, 1 and 1.017 au; January/July ratio 1.0690 (2026-12-10) |
| `celestial.limb_profile_err` (data accuracy): centre-to-limb profile vs Neckel and Labs 1994 at 450, 550, 650 nm | `tests/solar.rs`, leave-one-out: the table row nearest each wavelength predicted from its neighbours, mu 0.1 to 1 | <= 1% | **max 0.72%** (0.2% for mu >= 0.2; 1.3 to 2.3% only at mu = 0.05, the outer 0.1% of the radius) |
| `celestial.moon_irradiance_err` (physics): disc-integrated Moon irradiance vs the ROLO model | phases 5 to 90 deg, 20 instants | <= 10% (provisional) | not measured |
| `celestial.star_photometry_err`: rendered energy summed over each star's splat vs catalogue irradiance | `bench/scenes/celestial/night-sky-twin-peaks` (2026-01-18 06:00 UTC, new Moon, Sun below -18 deg) | <= 0.05 mag RMS | **0.00043 mag RMS** (luminance; max 0.00067, R/G/B 0.00044/0.00044/0.00043), GPU pass `celestial.sky`, 535 isolated stars in 150 fields of 1 deg at 1920 x 1080 (`examples/celestial-gpu.rs stars`, L40S, 2026-12-11): splat energy vs catalogue irradiance x the atmosphere's LUT transmittance. Earlier: 0.00096 mag RMS, CPU reference renderer (`celestial-sky render`, 22,616 stars, fisheye 1024^2). Separately, the photometry method (blackbody at catalogue V and B-V) errs by +3.1/-0.7/-4.9% R/G/B on the Sun and +4.2/+0.1/-3.5% on Vega (`tests/stars.rs`) |
| `celestial.star_astrometry_err_px`: rendered star centroids vs an ERFA (IAU SOFA, BSD) projection of the same catalogue | same scene with a 1 deg field of view | <= 0.1 px | **0.0080 px RMS, max 0.018 px** (3.33 arcsec pixels; 535 stars): splat luminance centroid vs ERFA `atco13` (airless) refracted by the engine's formula and projected in f64 (2026-12-11, L40S). Against the engine's own CPU projection: 0.0064 RMS, 0.016 max. Direction alone, `star_dir_from` (with diurnal aberration) vs ERFA: 0.015 arcsec RMS, 0.026 max (was 0.26 without diurnal aberration, `tests/stars.rs`) |
| `celestial.star_propagation_err_arcsec` (data accuracy): catalogue place propagated to the epoch vs ERFA `pmsafe` | `tests/stars.rs`, 100 random stars (90 Hipparcos, 10 Tycho-2, seed 20261210) plus 3 high proper motion, to 2026-01-18 | <= 0.01 arcsec | **1.4 x 10^-10 arcsec** |
| `celestial.integrated_starlight_ratio` (data accuracy): engine starlight (stars V >= 6.5, S10 in V) vs Pioneer 10 (Leinert 1998 Tables 35, 36, V = B^0.45 R^0.55) | `tools/check_starlight.py`, 872 cells of 10 deg | within 20% (provisional) | **0.71 median** (NGP 0.78, SGP 0.78, plane b = 0 0.65; RMS log ratio 0.38). Pioneer includes diffuse galactic light (20 to 30%, open question 11): starlight alone is 0.70 to 0.80 of Pioneer, giving 0.89 to 1.01. Poles vs star counts (Table 34, NGP 21 to 26): engine 23.5. Tycho-only: 0.44 |
| `celestial.night_sky_brightness_err`: zenith luminance on a moonless night (with airglow, see open question 4) vs a measured dark-site value | same scene | within 0.3 mag/arcsec^2 (provisional) | not measured |
| `pass.celestial` GPU ms p99 | `night-sky-twin-peaks`, `dive-orbit-to-valley` (`dive-orbit-to-grass` does not exist) | <= 0.08 ms | **0.046** night-sky-twin-peaks (24 views, p50 0.044); **0.059** dive-orbit-to-valley at night, **0.031** in daylight (24 poses each, 120 frames per pose). L40S, exclusive `gpu-lock`, P0 at 2,355 to 2,460 MHz in all nvidia-smi samples, busy pass ahead, `vis.depth` all sky (2026-12-11) |
| `celestial.sun_disc_integral_err` (physics): rendered Sun disc summed over pixel solid angles / pre_exposure vs `sun_irradiance_toa` | `celestial-gpu discs`, camera 10,000 km up (T = 1) | <= 0.5% | **+0.09 to +0.21%** at 60 deg fov (radius 4.3 px), **-0.006%** at 2 deg (radius 142 px); Moon disc vs its interim irradiance -0.04 to +0.33% (L40S, 2026-12-11) |
| `celestial.cpu_us` | unit bench (`per_frame_cost`) | <= 50 us | **12.0 us** (DE440 fit; main 10.8 us, interleaved at load 10; 26 to 31 vs 27 to 29 at load 50 to 60; see Budgets) |

## Reference material for evaluation

- JPL Horizons API and DE440/DE441: https://ssd.jpl.nasa.gov/horizons/ ; Park, Folkner, Williams and Boggs 2021, "The JPL Planetary and Lunar Ephemerides DE440 and DE441", AJ 161:105.
- Meeus, J. 1998, *Astronomical Algorithms*, 2nd ed., Willmann-Bell (ch. 7 dates, 12 sidereal time, 22 nutation, 25 Sun, 47 Moon).
- Bretagnon, P. and Francou, G. 1988, "Planetary theories in rectangular and spherical variables: VSOP87 solutions", A&A 202, 309. Files: https://ftp.imcce.fr/pub/ephem/planets/vsop87/ (used until `celestial-0009`; no longer in the code)
- Chapront-Touze, M. and Chapront, J. 1983, "The lunar ephemeris ELP 2000", A&A 124, 50; Chapront, J. and Francou, G. 2003, "The lunar theory ELP revisited (ELP/MPP02)", A&A 404, 735. Original files ftp://cyrano-se.obspm.fr/pub/2_lunar_solutions/2_elpmpp02/ (unreachable 2026-12-11); coefficients taken from the export in github.com/twjang/simple-elpmpp02-rs (generator and manifest removed by `celestial-0009`; ELP/MPP02 is no longer in the code).
- Petit, G. and Luzum, B. (eds.) 2010, *IERS Conventions (2010)*, IERS Technical Note 36 (obliquity eq. 5.40, Earth rotation angle 5.15, GMST 5.32). IERS Bulletins A and C (EOP and leap seconds).
- Kopp and Lean 2011 (TSI); Coddington et al. 2021 (TSIS-1 HSRS); Neckel and Labs 1994 (limb darkening); Darula, Kittler and Gueymard 2005 (solar illuminance constant).
- Kieffer and Stone 2005 (ROLO lunar photometry); Goode et al. 2001 (earthshine); Archinal et al. 2018 (IAU WGCCRE rotation models); Sato et al. 2014 (LROC WAC Hapke normalized albedo); Barker et al. 2016, Icarus 273, 346 (SLDEM2015 lunar topography).
- Leinert et al. 1998 (diffuse night sky brightness reference); Mallama and Hilton 2018 (planet magnitudes); Saemundsson 1986, Sky and Telescope 72, 70, and Bennett 1982, J. Navigation 35, 255 (refraction).
- Jensen, Durand, Stark, Premoze, Dorsey and Shirley 2001, "A Physically-Based Night Sky Model", SIGGRAPH (rendering prior art: moon, stars, airglow, zodiacal light).
- ERFA (BSD-licensed derivative of IAU SOFA), used offline only to produce star astrometry references.
- Evaluation only, never runtime: calibrated all-sky night photometry from dark sites (for example the US National Park Service Night Skies program), photographs of the Moon and the Milky Way with known time and place.

### Datasets and licences (build profiles per ADR 0003 and proposed ADR 0014)

Licence audit `celestial-0008`, all rows checked 2026-12-11 unless dated otherwise. "Facts clause" (ADR 0014 item 4) is accepted **provisionally** by the lead (2026-12-11): rows marked "open under the facts clause" may stay in git for development, but no binary release may depend on them. `celestial-0009` refitted the Sun and Moon series to public-domain DE440 and removed the VSOP87D and ELP/MPP02 tables and generators from git (2026-12-11); the raw files stay in `$STW_DATA/raw/celestial/vsop87/` and `elpmpp02_twjang/`, unused.

| Dataset | Used for | Licence (as understood) | Profile |
|---|---|---|---|
| JPL DE440 (`de440.bsp`, 119.8 MB, 1550 to 2650, sha256 in `tools/jpl_de440_manifest.json`, in `$STW_DATA/raw/celestial/jpl_de440/`) | Sun and Moon positions: the only input of `tools/fit_de440.py`, which generates `src/de440_series.rs` (celestial-0009) | **Public domain** by JPL's statement: "The data provided on this site are considered public domain" (https://ssd.jpl.nasa.gov/faq.html, checked 2026-12-11). NAIF: redistribution of unmodified kernels permitted (https://naif.jpl.nasa.gov/naif/rules.html) | open |
| IERS Conventions 2010 eq. 5.43 (Delaunay argument polynomials, Simon et al. 1994) and the IAU 2006 general precession p_A (Capitaine et al. 2003), constants in `tools/fit_de440.py` | argument polynomials of the identified (Delaunay) terms in `de440_series.rs`; the amplitudes, phases and term choice come from DE440 | published IERS/IAU standards (IERS Technical Note 36, https://iers-conventions.obspm.fr/), the same class as the IAU 1980 nutation row; numerical constants of the lunar and solar motion. Could be replaced by frequencies fitted to DE440 if a human prefers (see open question 8) | open under the facts clause |
| JPL DE440s (`de440s.bsp`, 32.7 MB, sha256 in `tools/jpl_de440s_manifest.json`, in `$STW_DATA/raw/celestial/jpl_de440s/`) | celestial-0003 comparison (`tools/moon_paths_check.py`); same coefficients as DE440 over 1849 to 2150 | **Public domain** by JPL's statement: "The data provided on this site are considered public domain" (https://ssd.jpl.nasa.gov/faq.html). NAIF: redistribution of unmodified kernels permitted (https://naif.jpl.nasa.gov/naif/rules.html). Caltech-operated, so not a 17 USC 105 work; public domain by declaration | open |
| Meeus table 22.A (IAU 1980 nutation, 63 terms) | nutation | IAU 1980 nutation series (Seidelmann 1982), facts from a published standard; transcription source github.com/soniakeys/meeus is MIT. (Meeus tables 47.A/B for the Moon were removed by celestial-0003) | open under the facts clause |
| IERS leap seconds, UT1-UTC (finals2000A) | time scales; fixtures | finals2000A from the USNO Rapid Service: "Distribution Statement A. Approved for public release: distribution unlimited" (https://maia.usno.navy.mil/, US Navy, federal work). Leap seconds: `leap-seconds.list` says "This file is in the public domain" (https://hpiers.obspm.fr/iers/bul/bulc/ntp/leap-seconds.list); the Paris `Leap_Second.dat` has no terms, so cite `leap-seconds.list` as the source | open |
| JPL Horizons output (DE441) | test fixtures only (evaluation); also geocentric vectors 1400 to 1550 and 2650 to 2800 in `$STW_DATA/raw/celestial/horizons/de441_outside/` (sha256 in `tools/jpl_de440_manifest.json`) for the validity check beyond DE440 | JPL SSD: "considered public domain" (https://ssd.jpl.nasa.gov/faq.html); 125 KB in `tests/fixtures/` | evaluation (open) |
| TSIS-1 HSRS v2 Extension (`tsis1_hsrs_binned_fs`, c2022-11-30), 1 nm bins embedded as generated code (`src/solar_data.rs`, 47 KB, 3,532 bins with coarser bins beyond 2,730 nm); raw CSV in `$STW_DATA/raw/celestial/tsis1_hsrs/` | solar spectrum, Sun irradiance and radiance | **CC BY 4.0** (LISIRD catalogue licence field `lds:cc_by_4.0`, https://lasp.colorado.edu/lisird/data/tsis1_hsrs, checked 2026-12-10 and 2026-12-11). Cite Coddington et al. | open |
| Neckel and Labs 1994, Table I (30 rows x 6 coefficients, transcribed into `src/solar.rs`) | limb darkening | published measurements (facts); transcription checked against the table's own F/I column. Scan: ADS `1994SoPh..153...91N` | open |
| CIE 1931 2 deg colour matching functions, 1 nm (`src/cie1931.rs`, 21 KB) | colour convention | CIE 015:2018 standard tables (CVRL copy). CIE's open-access dataset (DOI 10.25039/CIE.DS.xvudnb9b, https://cie.co.at/publications/open-access-datasets) states no licence, only a citation and "Copyright CIE" in the site footer. An international standard's numerical table, so open under the facts clause | open under the facts clause |
| LRO LOLA (SLDEM2015 or LDEM) and LROC WAC Hapke-normalised reflectance | Moon relief and albedo (celestial-0006) | PDS: "Data sets archived in the PDS are in the public domain" (https://pds-ppi.igpp.ucla.edu/faq.jsp). LROC: "Data products available through the LROC Data Node of the PDS or through NASA PDS interfaces are in the public domain"; website and curated products "are copyrighted" (https://lroc.im-ldi.com/about/terms; LROC operations moved from ASU to Intuitive Machines). Fetch from PDS only | open, scope per ADR 0014 items 2 and 3 (calibrated reflectance and elevation only, never the mosaics) |
| Hipparcos new reduction (van Leeuwen 2007, CDS I/311, `hip2.dat`) for astrometry; Hipparcos 1997 main catalogue (CDS I/239, `hip_main.dat`) for V and B-V | point stars V < 8 (41,057 of 45,585) | **CC BY-NC 3.0 IGO** (ESA's Hipparcos and Tycho licence page, checked 2026-12-10; the I/311 ReadMe itself states none) | research |
| Tycho-2 (Hog et al. 2000, CDS I/259) | point stars not in Hipparcos (4,528), and faint starlight in the Tycho-only map | **CC BY-NC 3.0 IGO** (stated in the CDS ReadMe) | research |
| Gaia DR3 (server-side HEALPix aggregate: per order-8 pixel, count and summed G, BP, RP fluxes of sources with G >= 8; 768 queries, 1.81 billion sources; raw CSV in `$STW_DATA/raw/celestial/gaia_dr3_hpx8/`) | Milky Way map (all starlight fainter than the point cut) | **CC BY-NC 3.0 IGO** (cosmos.esa.int/web/gaia-users/license, checked 2026-12-10; not ShareAlike as first assumed) | research |
| Gaia (E)DR3 passband zero points (ESA `GaiaEDR3_passbands_zeropoints_version2`) and DR3 documentation Table 5.9 (G-V and BP-RP vs B-V) | converting Gaia fluxes to V and B-V | published calibration values (facts) | open |
| SKY2000 v5 (Myers et al. 2001, NASA GSFC, CDS V/145; 299,460 stars to about V 11) | candidate open-profile replacement for Hipparcos and Tycho-2 | **No licence statement** in the ReadMe or the VO registry; author employment (civil servant vs contractor) unknown, so 17 USC 105 is not established; it also contains third-party data (Hipparcos, Tycho). CDS rule: "free of usage in a scientific context", commercial use "subject to rules depending of the origin" (https://cds.unistra.fr/vizier-org/licences_vizier.html, read from a Wayback copy of 2026-10-25: CDS refuses automated requests) | research; **blocking** for open |
| Yale Bright Star Catalogue 5th ed. (Hoffleit and Warren 1991, CDS V/50; 9,110 stars) | candidate open-profile source for the stars visible to the eye | HEASARC: the 4th edition "is copyright by Yale University Observatory" and Yale and/or the authors may "still retain the copyright" on the 5th (https://heasarc.gsfc.nasa.gov/W3Browse/star-catalog/bsc5p.html) | research; **not open** |
| Bessell 1990 (PASP 102, 1181) UBVRI passbands, B and V transcribed into `src/stars.rs` | synthetic photometry, colour temperature | published measurements (facts) | open |
| CALSPEC `alpha_lyr_stis_012` (Bohlin, STScI), 1 nm means 300 to 1,100 nm in `tests/fixtures/vega_calspec_1nm.csv` (14 KB) | test fixture (photometry check) | MAST: "licensed under CC0" for most data, HLSPs under CC BY 4.0 (https://archive.stsci.edu/data_use.html); STScI asserts no copyright (https://www.stsci.edu/copyright). Either is open; attribute Bohlin | evaluation (open) |
| Leinert et al. 1998 Tables 35 and 36 (Pioneer 10, Toller 1981), transcribed into `tests/fixtures/` | integrated-starlight check | published measurements (facts) | evaluation |
| ROLO lunar model (Kieffer and Stone 2005, AJ 129, 2887), planned for celestial-0006 | Moon irradiance reference | article "(c) 2005. The American Astronomical Society. All rights reserved" (https://pubs.usgs.gov/publication/70029564); whether the authors wrote it as federal employees (17 USC 105) is unconfirmed; the coefficients are numerical facts only under the facts clause | evaluation now; **blocking** for runtime use until resolved |
| ERFA 2.0.1.5 via pyerfa (BSD-3), offline | astrometry fixtures (`stars_erfa_pmsafe.csv`, `stars_erfa_altaz.csv`); `stars.rs` ports `pmsafe`/`starpm`/`starpv` | BSD-3 | open |

## Open questions

1. **What counts as sky data, and the Moon-map line.** ADR 0014 (`celestial-0008`, Proposed, lead decisions incorporated): maps of other bodies only as calibrated physical quantities with illumination removed, checked mechanically (reflectance vs incidence-angle correlation under 0.1); generated tables count as redistribution; theory coefficients without a licence (VSOP87, ELP/MPP02) are `open` under a provisional facts clause, with `celestial-0009` (DE440 refit) required before any binary release (done 2026-12-11: no VSOP87 or ELP/MPP02 numbers remain in git). Contacting LTE (IMCCE's successor) is an owner option, not an agent action.
2. **The open build has no star source yet.** Measured in `celestial-0005`: Gaia, Hipparcos and Tycho-2 are all CC BY-NC 3.0 IGO, so all are `research` only. The Tycho-only faint map carries 48% of Gaia's faint light (38% within 10 deg of the plane, 69% above 60 deg), and total starlight fainter than V 6.5 drops from 0.71 to 0.44 of Pioneer 10. Proposed: verify SKY2000 v5 (NASA, to about V 11) as public domain and use it for the open profile's points and faint map, then scale the faint map per pixel by the Gaia/SKY2000 ratio only if a ratio map counts as derived facts (needs a human decision; if not, the open profile ships the deficit, documented). Next candidate: US Naval Observatory catalogues (UCAC4, UCAC5, USNO-B1.0) and other US-government works, task `celestial-0010`; their licence must be verified, including merged third-party columns (ADR 0014 item 7).
11. **Diffuse galactic light is missing.** Starlight scattered by interstellar dust adds 20 to 30% to the Milky Way's brightness (Leinert et al. 1998, sect. 10) and is why the engine's star data sit at 0.71 of Pioneer 10 photometry. It follows the dust, not the stars. Proposed follow-up task: a DGL term proportional to a measured dust map (Planck or SFD reddening), scaled to Pioneer.
3. **Compositing order with `atmosphere`.** Resolved in `celestial-0007` without an atmosphere change: `celestial.sky` runs after `atmosphere.composite` and applies the atmosphere's LUT transmittance itself (see Outputs). Remaining gap: the atmosphere has no Moon as a light source, so a full-Moon night sky is as dark as a moonless one (contact sheet `gallery/2026-12-11/810`).
4. **Who owns airglow and zodiacal light?** Airglow (upper-atmosphere emission at 90 to 100 km) is usually the largest part of natural night-sky brightness. Proposed: `atmosphere` owns airglow (it is in the air), `celestial` owns zodiacal light and starlight. Without airglow, `night_sky_brightness_err` cannot pass.
5. **Refraction and lighting.** Near the horizon the Sun's apparent position is up to about 35 arcmin above its geometric one. Proposed: below 100 km camera height every consumer uses the refracted (apparent) direction, because that is the direction sunlight arrives from; the atmosphere's straight-ray LUTs are evaluated along it. Needs `atmosphere` and `lighting-gi` agreement. In `celestial.sky` (celestial-0007) every drawn object is refracted at the camera; `lighting-gi` still uses the true direction.
6. **The bench's sun time.** `flight-camera` names 2026-06-21 18:00 UTC as "local noon MDT, high sun" for the stress path. In the Natural Present there are no time zones; at that instant the Sun is at azimuth 126 deg, elevation 64.7 deg, 1 h 28 min before solar noon (19:28 UTC, 72.8 deg south). Fine for the path, but the description should say so. Proposed: bench paths always name UTC; nothing in the engine uses civil time.
7. **Deep time (`time-slider`).** The DE440 series are valid 1550 to 2650 only (`celestial-0009`: 4 to 8 arcsec within 50 years outside, tens to over 100 within 150; VSOP87 and ELP were good for several thousand years). Wider needs a fit to DE441 (-13,200 to +17,191; the kernel is several GB, so sample it through Horizons or a segment extract to stay under 1 GB) or a long-period theory; at 18,000 years ago (Lake Bonneville) delta T is uncertain by hours, precession needs a long-term model (Vondrak, Capitaine and Wallace 2011, A&A 534, A22, valid +/-200,000 years), and nearby stars move by degrees (Barnard's star at 10.4 arcsec/yr moves about 50 deg; linear propagation also fails). Out of scope for the baseline; `SkyState::compute` returns `Err(OutOfValidity)` outside 1550 to 2650 CE until handled.
8. **Moon accuracy.** Resolved by `celestial-0003` (ELP/MPP02, 0.60 arcsec) and refit to DE440 by `celestial-0009`: 1,075 Moon terms reach 0.52 arcsec geocentric, 0.65 topocentric; the floor with DE440 itself is 0.12 (our IAU 1980 nutation). The residual is a dense floor of sub-0.01 arcsec terms, so accuracy trades almost linearly against term count: about 0.3 arcsec costs about 1,250 terms over 1850 to 2150 only. Open: the identified terms use IERS 2010 / IAU 2006 argument polynomials (published constants, facts clause); refitting those frequencies to DE440 too would make the series depend on DE440 alone.
9. **Eclipses.** A solar eclipse falls out of geometry only if both the disc renderer and the irradiance handed to `lighting-gi` account for the Moon covering part of the disc; a lunar eclipse needs Earth's shadow, reddened by refraction through Earth's atmosphere. 2026-03-03 had a total lunar eclipse visible from Utah. Not planned for M2; noted so nobody hard-codes "full Moon is bright".
10. **Approximations accepted for now:** polar motion ignored (under 0.5 arcsec), TDB taken equal to TT (under 2 ms), IAU 1980 nutation instead of 2000A (tens of milliarcseconds), diurnal aberration ignored in `star_dir_ecef` (0.3 arcsec; `star_dir_from`, used by the GPU pass, includes it). Each is far below the targets; listed so they are choices, not accidents.

## Log

- 2026-12-10: spec written (claude-agent-celestial). M0 to M1. First slice `stw-celestial`: Sun from truncated VSOP87D (621 terms, truncation error under 0.05 arcsec), Moon from Meeus ch. 47 (ELP-2000/82), IAU 1980 nutation, IAU 2006 obliquity and GMST. Against Horizons DE441: Sun geocentric max 0.132 arcsec, Moon max 9.82 arcsec (1950 to 2050); azimuth/elevation at Twin Peaks Sun max 0.44, Moon max 5.13 arcsec. 19.5 us per `SkyState::compute`. Chart: `gallery/2026-12-10/190-celestial-sun-moon-paths.png`.
- 2026-12-10: celestial-0004 (claude-agent-sky2). Sun spectrum, irradiance and limb-darkened disc. TSIS-1 HSRS Extension (CC BY 4.0) embedded at 1 nm: 1,361.49 W/m^2 at 1 au (+0.051% vs TSI 1,360.8), Rec.709 [213.2, 193.3, 187.7] W/m^2, 134.6 klx. Neckel and Labs 1994 Table I transcribed (row 365.875 nm is misprinted in the source: coefficients sum to 0.998; rows are normalised). Disc radiance per channel is an exact fifth-order polynomial in mu; its disc integral matches irradiance to 0.0023%. Shared colour integration in `spectral` for atmosphere-0007. Kurucz (atmosphere reference) vs TSIS-1: blue channel 2.1% lower. Gallery 320.
- 2026-12-10: celestial-0005 (claude-agent-sky2). Stars and Milky Way, research profile. 45,585 point stars V < 8 (Hipparcos 2007 astrometry with 1997 photometry, Tycho-2 fill, V = VT - 0.090 (BT-VT)), propagated by a port of ERFA `pmsafe` (1.4e-10 arcsec vs ERFA), placed by `SkyState::star_dir_ecef` (0.26 arcsec vs ERFA `atco13`). Colour: blackbody with matching synthetic B-V (Bessell 1990 passbands, Sun-calibrated zero points; Vega checks V 0.027, B-V 0.005), errors up to 5% per channel. Milky Way: Gaia DR3 aggregated server-side into HEALPix order 8 (1.81 billion sources G >= 8; anonymous archive jobs stop at 60 s, so 768 queries of 2.5 to 13 s each), converted with Gaia Table 5.9, cut-mismatch stars added from the catalogues. Starlight vs Pioneer 10: 0.71 median, consistent with Pioneer's 20 to 30% diffuse galactic light; Tycho-only map has 48% of Gaia's faint light. Licences: all three catalogues CC BY-NC 3.0 IGO (research); Gaia is not ShareAlike as the spec assumed. Gallery 320 (night sky, starlight chart).
- 2026-12-11: celestial-0003 and celestial-0008 (claude-agent-moon). Moon from ELP/MPP02 (LLR constants) truncated at 0.02 arcsec / 0.02 km (849 of 35,901 terms; truncation error max 0.73 arcsec, 0.50 km over 1900 to 2100, 2.2 arcsec over 1000 to 3000), light time from the series rate, P,Q and the J2000 obliquity to ICRS, then the stars' ICRS-to-date rotation. Horizons: geocentric max 0.602 arcsec (was 9.82), Twin Peaks az/el max 0.605 (was 5.13), light-time range max 0.38 km. Horizons' `delta` turned out to be the light-time range (DE440s reproduces it to 0.004 km), which explained the old 46.8 km. Both paths measured: full ELP/MPP02 0.105 arcsec, DE440s 0.098 (pnm06a). Earth velocity now from VSOP87D's analytic derivative in the same pass (was two more VSOP evaluations); branch-free sin/cos (`fastmath`) with 4 partial sums. `SkyState::compute` 18.5 to 25 us vs 26 to 30 us on main (same probe, shared machine). Licence audit: VSOP87 and ELP/MPP02 have no licence grant (IMCCE reserves commercial use), DE440 is public domain, IERS and CALSPEC open, SKY2000 unresolved, Yale BSC5 not open; ADR 0014 proposed. Gallery `2026-12-11/510`.
- 2026-12-11: celestial-0009 (claude-agent-de440). Sun and Moon refitted to JPL DE440 (public domain); VSOP87D and ELP/MPP02 tables, generators and manifest removed from git. `tools/fit_de440.py` fits longitude, latitude and distance in the J2000 ecliptic over 1550 to 2650 by greedy frequency analysis (windowed FFT peaks, candidates scored by explained energy: next Poisson power, Delaunay combination, or free frequency), least squares by QR (normal equations failed over 11 centuries: Poisson powers of long periods are near-collinear with the polynomial), and pruning; generates `src/de440_series.rs` (1,665 terms, 158 KB; Moon 1,075, Sun 590), reproducible byte for byte from DE440 by `tools/regen_de440.sh` (two independent from-scratch runs gave identical output; about 21 minutes at load 10 to 40). Horizons: Moon geocentric max 0.522 arcsec (ELP 0.602), distance 0.33 km, Twin Peaks 0.653 (0.605); Sun 0.095 (VSOP 0.132), Twin Peaks 0.509 (0.437, cause not isolated). Apparent place for both bodies is `x - tau dx/dt` from the series rate; the Earth's velocity for stellar aberration is `-dS/dt` (stars vs ERFA still 0.256). `SkyState::compute` 12.0 us vs main 10.8 us interleaved at load 10 (+11%). `SkyState::compute` returns `Err(OutOfValidity)` outside 1550 to 2650 (lead decision). A 1850 to 2150 fit (the span first specified) was 0.62 arcsec inside but 100 to 6,400 arcsec outside it, so the shipped fit spans all of DE440; beyond it (Horizons DE441) the error is about 5 arcsec within 50 years and tens to over 100 within 150. Gallery `2026-12-11/540`.
- 2026-12-11: celestial-0007 (claude-agent-celestial3). GPU pass `celestial.sky`: Sun and Moon discs, 45,585 star splats and the Milky Way cube in one render-core pass, added into `color.hdr` after `atmosphere.composite` with the atmosphere's LUT transmittance (compositing order settled without an atmosphere change). Refraction at the camera (Saemundsson true to apparent for stars; Bennett plus 3 fixed-point steps apparent to true for discs and the Milky Way, so both agree to 0.005 arcmin; standard-atmosphere scale at the camera height). Diurnal aberration added (`star_dir_from`): stars vs ERFA `atco13` 0.26 to 0.026 arcsec max. `Tt` converts from and to `core_coords::SimTime`; `SkyState::compute` takes either. Measured on the L40S (bench `celestial-gpu`, scene `bench/scenes/celestial/night-sky-twin-peaks`): star photometry 0.00043 mag RMS, astrometry 0.0080 px RMS (max 0.018) vs ERFA at 1 deg fov, Sun disc integral within +0.21% (60 deg fov) and -0.006% (2 deg) of `sun_irradiance_toa`, `pass.celestial` p99 0.046 ms (night sky), 0.059 ms (dive-orbit-to-valley at night), 0.031 ms (same, day). Milky Way background around measured stars / HEALPix map x transmittance: median 1.02 (p10 0.69, p90 1.69: nearest-pixel map vs 2 x 2 subsampled cube, a resolution check rather than a calibration). Not done: planets (no cleared ephemeris), earthshine and the real Moon (`celestial-0006`; interim Allen V(alpha) uniform disc), airglow, moonlit sky (atmosphere has no Moon light source). Research profile only; open builds use `SkyData::none()` (discs only) until `celestial-0010` clears a star source. Gallery `2026-12-11/810`.
  **Integration note for `apps/stw`** (owned by render-core-0010; not edited here). In `Engine::new`, replace `add_slot(&mut graph, "celestial.sky")` (after the atmosphere passes, before clouds) with:
  ```rust
  let link = stw_celestial::sky_pass::AtmosphereLink {
      layout: stw_atmosphere::sky_pass::consumer_layout(&gpu.device),
      reads: stw_atmosphere::sky_pass::CONSUMER_READS,
      bind_group: stw_atmosphere::sky_pass::consumer_bind_group,
  };
  let data = SkyData::load(&SkyData::default_dir(), "research").unwrap_or_else(|_| SkyData::none());
  let celestial = stw_celestial::sky_pass::add_sky_pass(&mut graph, &gpu, &data, link);
  ```
  then `set_timing_group(SKY_PASS, "celestial")` with budget `sky_pass::BUDGET_MS` (0.08), and remove `celestial.sky` from `glue::SLOTS`. In `Engine::render`, after the atmosphere feed: `celestial.lock().unwrap().frame = CelestialFrame { sky: Some(sky_state), camera_ecef: cam.pos, view_proj: view_proj_rte_f64(&cam), pre_exposure: pre, width, height }`, with `sky_state = SkyState::compute(sim_time, EarthOrientation::assume_ut1_eq_utc(sim_time.into()))` once per frame (12 us). `view_proj` must be the same camera-relative matrix the atmosphere gets; the pass reads `vis.depth` (0 = sky) and the atmosphere's transmittance LUT, so it must be registered after `atmosphere.lut` and `atmosphere.composite`. Read `celestial.lock().unwrap().drawn` for what was drawn. Star data stays under `$STW_DATA/derived/celestial/`; without it the pass draws the Sun and Moon only.

### 2026-12-12, celestial-0011, lunar observers

2026-10-26T02:00 UTC, 40.701214 -111.858794 looking at azimuth
86.897°, pitch 20.82°, 4° vertical field, 1280x720. At f/8, 1/125 s,
ISO 100 the 8-bit gray >195 diameter was 0.534° vs PyEphem 0.543°.
Direct horizontal light proxy 683 times green times sin(elevation)
was 0.072 lx. See [Kyba et al.](https://doi.org/10.1093/astrogeo/atx025)
for field variability. The disc lacks lunar albedo data (0006).

### 2026-12-13 | Natural night background (0012, proposed ADR 0063)

The diffuse pass now evaluates a finite 85 to 95 km shell on the same
apparent ray as stellar extinction. The forward chord difference divided
by 10 km approaches the van Rhijn factor for thin layers. Radii and
camera altitude in the atmosphere uniforms are already in km. Trial 02
scaled them twice and lost the horizon gradient. See [optical night sky brightness,
stratospheric measurements](https://doi.org/10.3847/1538-3881/abbffb)
and [the multiband natural sky model](https://academic.oup.com/mnras/article/501/4/5443/6056493)
for the underlying geometry.

The 115 microcd/m² emission, RGB approximation and half-hemisphere
scattering weight are trial parameters. They are not a site-specific
measurement. This pass does not yet model solar activity, chemistry,
zodiacal light, spatial airglow waves or the full limb seen from orbit.
The separate ground lighting floor is unchanged. The Milky Way draw
flag now includes the diffuse emission even without a catalogue.

To repeat the motion check use the live player with these arguments
and the research catalogue installed under STW_DATA.

```
--stand 40.676,-111.84182,182,27 --fov 66 --utc 2026-08-12T04:10 --clock-rate 540 --observer eye --taa on --wb scene
```

### 2026-12-13 | Stellar motion and scintillation (0013)

The observer now samples the ephemeris at every changing world instant.
The old minute increments moved a star by up to a quarter degree.
The point shader uses four temporal bands with phases hashed from the
catalogue index. Exposure duration and accelerated frame intervals
suppress fast variations. The effect diminishes at high elevation angles
and vanishes at 16 km observer altitude. The catalogue probe disables
the modulation. This is a visual approximation, without a measured
turbulence profile. See [Principles of Stellar Interferometry](https://ecommons.cornell.edu/bitstream/1813/41240/3/Principles-of-Stellar-Interferometry.pdf)
for physical context. Replay sky-09 in real time to inspect it.

### 2026-12-25 | Audit (audit-celestial)

Every line read. Three faults fixed, each with a test that failed first: the t^5 term of the mean
obliquity was 1000 times too large (0.5 arcsec at 2650, nothing today); `assume_ut1_eq_utc` applied a
leap second 68 s early (a 15 arcsec step back, last on 2016-12-31); the interim moonlight stopped falling
at 150 deg of phase, so a new Moon sent 1.4 mlx. `tests/almanac.rs` checks the app's own time chain
against US Naval Observatory places from 1800 to 2049: Sun within 1.6 arcsec, Moon within 23 (its
remainder is TT - UT1, which the leap-second table does not know before 1972 or in the future).
Known and open: a star behind the Moon's disc is still drawn (`star_vs` has no Moon test).
