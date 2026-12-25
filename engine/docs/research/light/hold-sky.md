# hold-sky: what the sky ADRs promise, and which test holds each promise

Layers atmosphere and celestial, 2026-12-25. Tests marked A are in `layers/atmosphere/tests/laws.rs`,
C in `layers/celestial/tests/laws.rs`. Both run on the CPU alone. "Had" means the test existed before.
hold-light tests measured brightness; nothing here does.

**Status, 01:16.** C: 6 of 7 ran and passed (pod 7, 00:53); `no_place_of_the_sun_breaks_the_frame` failed because
the test gave the pass no perspective camera; corrected, not compiled again. A: never ran. The first
build stopped on one type error (corrected); no build slot came after that. No test has been seen to
fail on a wrong value yet. So "test" below means written, and proven only for those six.

## Laws

| Law | Test |
|---|---|
| Transmittance of a path is the product of its parts (integral, and table to the top) | A `transmittance_of_a_path_is_the_product_of_its_parts` |
| Air that only scatters returns all the light: back to space + sky + beam = sun | A `air_that_only_scatters_returns_all_the_light` |
| With real air and ground albedo 0, 0.15, 0.8: ground and space get no more than the sun sends | A `scattered_light_never_exceeds_what_the_sun_supplies` |
| A black object far away takes the horizon sky's colour without a step | A `a_far_black_object_takes_the_colour_of_the_horizon_sky` |
| Sunset and twilight, minute by minute on three dates: no jump, no change of pace | A `the_sky_is_continuous_from_day_to_night`, `the_drawn_sky_has_no_step_in_twilight` |
| Ground, 3 km and orbit see one sky: whole ray = first part + dimmed rest | A `ground_mountain_and_orbit_share_one_sky` |
| Finite, never negative light: sun at 90, 0, below 0 and -90 deg, eye from -50 m to 36,000 km | A `no_sun_or_view_breaks_the_model`; C `no_place_of_the_sun_breaks_the_frame` |
| The beam bends as the disc does | A `the_beam_and_the_disc_bend_alike` |
| Sun and Moon with refraction, and the lit share, against JPL Horizons | C `refracted_places_and_phase_match_horizons` |
| Sunrise and sunset, and the Moon's quarters, against the US Naval Observatory | C `the_sun_rises_and_sets_when_the_almanac_says`, `the_phases_of_the_moon_come_on_time` |
| Refraction never swaps two heights | C `refraction_keeps_the_order_of_heights` |

## Promises by ADR

| ADR | Promise | Held by |
|---|---|---|
| 0014 | Sun within 0.095 and Moon within 0.52 arcsec of Horizons | had: `horizons.rs` (gates 0.3 and 1.0) |
| 0014 | No answer outside 1550 to 2650 | had: `out_of_validity_is_an_error` |
| 0014 | The state is a function of time alone; world frame is a rotation of the star frame | C `the_star_frame_is_a_rotation_at_every_date` |
| 0014 | Moon appearance comes from data and the sun's direction, no baked shading | none possible: there is no Moon map yet (celestial-0006). Item 3's check belongs to its pipeline step |
| 0014 | Licences, no photographs, tables only from sources that allow it | none possible: a rule for people, not for numbers |
| 0014 | `SkyState::compute` under 50 us | none here: a time, and the pods are shared. `per_frame_cost` prints it |
| 0021 | Aerosol 0.050 at 550 nm; same profile, phase function and single-scattering albedo | A `clean_summer_changes_only_the_amount_of_aerosol` |
| 0021 | 0.55 of green light reaches the eye from Lone Peak (0.43 before) | same test |
| 0021 | The Dive keeps 0.082 until a human accepts | same test holds the preset. Which one the app loads is app code: no app build tonight |
| 0021 | Visible diffuse share 0.096 | a measured value: hold-light |
| 0022 | Factors are arithmetic: solar x colour weights x scattering shape | A `band_factors_are_the_arithmetic_they_claim` |
| 0022 | Extinction, transmittance and the sun are untouched; the shaders get the same factors | A `band_factors_leave_the_beam_alone` |
| 0022 | Other presets keep factor 1 | same test |
| 0022 | Sky hue and dE2000 against libRadtran | had: `sky_and_haze_match_the_spectral_reference` (luminance); dE2000 needs the bench |
| 0032 | Polarised radiance never above the total; most polarised at 90 deg from the sun | none possible: `atmosphere.polarised` is not built. Whoever builds it owes both tests |
| 0040 | 16 heights, 250 m apart, equal to the sun at that height | had: `solar_table_matches_independent_samples` |
| 0040 | Higher ground gets more sun; no bands between entries; r/g at 3.0 km within 5% of libRadtran | A `the_sun_table_is_smooth_in_height` |
| 0040 | The reference sun is never 0 in a channel | same test |
| 0040 | The sun is 0 below the point's own horizon and gets there smoothly | A `the_direct_sun_sets_without_a_cut` |
| 0040 | `SUN_FADE_DEG` goes; passes read the sun per pixel | not built on the base: the fade is still in the app |
| 0063 | Airglow passes through the air before clouds; no change to stars, noise or surface light | none on the CPU: it is one line of `celestial_sky.slang` |
| 0064 | The second light has its own azimuth and leaves the first alone; off means zero | A `the_twilight_light_leaves_the_first_light_alone` |
| 0064 | Moonlight follows phase and sun | C `moonlight_follows_the_phase_and_the_sun`; new Moon: audit-celestial 44878949 |
| 0064 | Only the first light casts shadows; the summed irradiance and the aerial integral hold both | none on the CPU: app and shader code |
| 0064 | Twinkling follows the ephemeris clock and fades with exposure and height | had: `star_fluctuations_filter_in_time_and_altitude` |
