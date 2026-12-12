# ADR 0039: One world clock with live controls; the season follows the date

**Status:** Accepted (2026-12-12, lead under owner delegation)
**Date:** 2026-12-12
**Affects:** `apps/stw` (owner of the clock and the controls), `core-coords` (`SimTime`), and every dated input: `celestial`, `clouds` (snapshot choice and advection time), `terrain` (seasonal albedo pages), `trees-conifer` (phenology day), `snow-ice`, `water-lakes` (month), `atmosphere` (aerosol profile). Builds on ADR 0020 (one world date), which stays Proposed; this ADR adds the runtime half that 0020 left out ("a date change needs a reload (not built)").

## Context

The owner (2026-12-12) wants "an amazing, combined, easy-to-edit time-of-day and seasonal system": scrub the time and step days or months live, and have the season come from the date, not from separate switches. Weather comes later.

What drives time and season today (read from `apps/stw/src/main.rs` and `engine.rs`, 2026-12-12):

| Input | Set by | Changes live? |
|---|---|---|
| Sun, Moon, stars (`celestial`) | `--utc`, default 2026-10-01T22:30 | yes: T / G shift 30 min, wrapping inside the same day (the date never advances) |
| Land albedo season (`terrain`) | composite nearest the day of year at startup; built: fall (day 274) and June (day 173) | no |
| Forest phenology day (`trees-conifer` stand) | the albedo composite's `centre_doy`, not the date | no |
| Lake level raster (`water-lakes`) | world month at startup; per frame it reads `utc.1` and the UTC hour | partly (raster fixed) |
| Snow (`snow-ice`) | `--snow`; without `--utc` it moves the whole world to 2026-12-07T20:30 | no |
| Cloud snapshot (`clouds`) | Valley View profile: `era5-<date>T<hour>-blcu` if built, else silently the default `era5-2012-06-25T18` (June, whatever the date) | no |
| Cloud advection time | seconds since the app started, not world time minus snapshot time | n/a |
| Aerosol (`atmosphere`) | `--stand` picks the clean-summer profile whatever the date | no |

So one frame can show an October sun, June clouds and fall land, and two of the eight inputs follow the keys. There is no way to step a day, run the clock, or ask for "sunset".

## Decision

1. **One clock.** `WorldClock { t: SimTime, rate: f64 }` in `apps/stw` (moves to `core-coords` when a second app needs it). `t` is the world instant (UTC in and out); `rate` is world seconds per real second (0 paused, 1 real time). Each frame `t += rate x dt`. Headless and bench runs use `rate = 0` unless a path sets it, so frames stay a pure function of the path (determinism rule 3).
2. **Every dated input reads `t`, through its existing frame input or setup call, and nothing else.** Per input, the app derives one key from `t`: sun, Moon and stars (exact instant, live); lake month and hour (live); clouds `seconds_since_snapshot = t - t_snapshot` (live); albedo window, phenology day, snow field, cloud snapshot, aerosol profile (keys that change only when the date crosses into another built product). Time-of-day changes never reload anything.
3. **Season changes reload in the background, then swap.** When a key from decision 2 changes, the app loads the new product on a worker thread (albedo pages 130 MB, snow field, snapshot) and swaps it in on a frame boundary; until then the old one keeps rendering and the HUD shows "loading <input> for <date>". No restart. A key with no built product within its ADR 0020 tolerance keeps the nearest one and shows the offset in the HUD (ADR 0020 decision 5), instead of the silent fallbacks of today.
4. **Controls (owner-facing, one place).**
   - CLI: `--utc YYYY-MM-DDTHH:MM` (as today) or `--date YYYY-MM-DD` with `--at <moment>`, where a moment is a time computed from the ephemeris at the camera for that date: `sunrise`, `noon`, `golden` (sun 6 deg, evening), `sunset`, `civil` (sun -6 deg), `nautical` (-12 deg), `night` (-18 deg), `midnight`, or `HH:MM` local solar time. `--clock-rate R` sets `rate`. `--snow` stops changing the date (it only turns on the snow layer); scenes are dates (decision 5).
   - Keys: T / G plus or minus 30 min (as today, now carrying across midnight), Shift+T / Shift+G plus or minus 5 min, `.` / `,` plus or minus 1 day, `>` / `<` plus or minus 1 month, R cycles the clock rate (paused, 1x, 60x, 600x), digits 1 to 7 jump to the moments above on the current date. The HUD line shows the local date and time, the sun and Moon elevation, the Moon phase, and each seasonal input's data date and offset.
5. **Scenes are a small TOML file** (`apps/stw/scenes.toml`): name, world instant, optional place and view, for example `valley-view = 2012-06-25T21:00`, `fresh-snow = 2026-12-07T20:30`, `dive = 2026-10-01T22:30`. `--scene NAME` loads one. Adding a scene is one line; this is the "easy to edit" part.
6. **Room for weather.** Weather is one more dated input under decision 2 (a key per snapshot hour, reloaded under decision 3). Nothing here assumes clear skies.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Separate switches per input (`--season`, `--month`, `--snow-date`) | The state today; it builds inconsistent worlds (ADR 0020 already rejects per-layer dates) |
| Interpolate between seasonal products (blend fall and June albedo by day) | Only two seasons are built; a blend of two composites is not a measured day and hides the gap. Later, when 16-day windows exist for the whole year, a blend between neighbouring windows is cheap and removes the swap |
| Restart the engine on a date change | Simple, but takes seconds and loses the camera and history; the owner asked for live stepping |
| A clock owned by `core-coords` now | Only `apps/stw` runs the world today; moving it is a later, mechanical change |
| Wall-clock time as the default | Breaks determinism (rule 3) and the bench; the windowed app may offer `--clock now` later |

## Consequences

- `apps/stw` gains a small clock module, a background loader for seasonal products, the moment solver (bisection on `celestial` sun elevation, about 40 `SkyState::compute` calls, 1 ms) and the key bindings.
- `clouds`: the advection time becomes world time minus snapshot time (a one-line change in the app's frame input; no `clouds` crate change).
- `terrain`, `snow-ice`, `trees-conifer`, `water-lakes`: each exposes "open for date" (terrain and lakes already do) so the app can reload; the swap must be safe against in-flight GPU work (resources replaced on a frame boundary).
- Determinism: headless runs keep `rate = 0`; a path that wants time-lapse names its rate.
- The seasonal products themselves are the real limit: two albedo seasons, one snow field on the pod, Valley View and default cloud snapshots. The system makes the gaps visible (HUD offsets); filling them is data work in each layer.

## How we would know we were wrong

- The background swap of albedo pages hitches the frame (p99 above budget at the swap): then precompute every season at startup or blend.
- The owner uses scenes and moments but never the month step: then drop the month step and keep the file.
- Layers start keeping private clocks again (a second time source in a frame input): the rule in decision 2 is not enforced and needs a test.
