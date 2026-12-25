# Layer: Time of day and seasons (`time-slider`)

**Maturity:** M0 (not specced). Owner request 2026-12-12: one world clock and date with live controls, seasons driven by the date; later deep time (Lake Bonneville). The control design is ADR 0039 (Proposed), building on ADR 0020 (one world date, Proposed).
**Bands:** all.
**Depends on:** `core-coords` (`SimTime`), `celestial`, and every dated input listed in ADR 0039.

## Tools

- `tools/audit_all.sh`, `audit_night.sh`, `audit_moon.sh`: the time-slider-0001 audit renders (live engine, headless, on the pod through `tools/remote`).
- `tools/cloud_pops.py ON.mp4 OFF.mp4 ON.log`: per-frame change of the clouds' contribution along a recorded path (clouds on minus off, 8x8 block means), with clipmap events from `STW_CLOUD_STATS=1` (apps/stw prints `stw: cloudstats FRAME VALID ENABLED REANCHOR TEXELS`).
- `tools/twilight_ab.sh OUT TAG`: owner-pose twilight stills with `--stats` ground light, plus the orbit stills check.

- `tools/night_series.sh OUT SET`: stills of one evening, night or dawn in one process, with a table (sun, light, exposure, white balance, median colours) and a contact sheet.

## Log

- 2026-12-12: time-slider-0001 audit (claude-agent-tod1). Gallery 1430 to 1437, journal 2026-12-12. Twilight sun fade changed from (-6, 2) to (-2, 0.5) deg in `apps/stw` (ground illuminance at sun -3.6 deg: 1,420 to 70 lx).
- 2026-12-24: time-slider-0006, sunset to starlight (swarm night), ADR 0108 (Proposed). The sun sets by height, one exposure program from day to starlight, blue hour stays blue, sky rays split at the edge of Earth's shadow, scattering table free of half-float steps. Reference numbers: `cargo run --release -p stw-atmosphere --example twilight_table`.
