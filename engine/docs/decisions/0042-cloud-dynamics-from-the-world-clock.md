# ADR 0042: Cloud dynamics from the world clock: hourly interpolation, continuous advection, cumulus life cycles

**Status:** Accepted (2026-12-12, lead under owner delegation; the life-cycle and coverage-octave composition in cl_coverage to be agreed with clouds-0021)
**Date:** 2026-12-12
**Affects:** `clouds` (field, density, march, shadow, sky), `apps/stw` (cloud keys from the world clock), `pipeline/clouds` (hourly boundary-layer cumulus variants). Refines ADR 0039 decision 2 for clouds. Builds on ADR 0020 (one world date) and ADR 0041 (coverage organisation, whose parameter block this appends to).

## Context

The owner wants "perfect realism, including cloud dynamics": clouds that drift with the wind, form, grow and dissipate, following the world clock. This is what the engine does today (read from `apps/stw/src/main.rs`, `engine.rs` and `layers/clouds`):

- **One snapshot for the whole run.**
  - The snapshot is picked once at startup: `era5-<date>T<hour>-blcu` if it exists, else `era5-2012-06-25T18`.
  - Only T21 has a `-blcu` variant. `$STW_DATA/derived/clouds/snapshots` holds all 24 hours of 2012-06-25 (ERA5, 0.25 deg) but only one cumulus variant.
- **Advection time is app time, not world time.**
  - Noise is displaced by `wind x seconds_since_snapshot` (`density.rs`, `cloud_field.slang`).
  - `seconds_since_snapshot` is `cloud_time_s`: seconds since the app started, times the clock rate, not world time minus the snapshot's valid time. ADR 0039 decision 2 already says it should be the latter.
- **No change of state.** The cumulus shapes are a fixed noise field translated by the wind. Nothing forms, grows or dissipates, and an hour of world time moves the whole pattern rigidly about 18 km at 5 m/s.
- **The `set_field` swap is not continuous.**
  - `set_field` (clouds-0016) is a reset: history, re-bake and shadow catch-up.
  - Swapping snapshots on the hour would snap the field. The cover changes discontinuously, and so does the advection offset, because `wind x (t - t_snap)` restarts at 0.

**Measured cloud lifetimes.** Dawe and Austin 2012 (ACP 12, 1101, LES of BOMEX shallow cumulus, 2,921 tracked clouds with complete life cycles) found:
- Lifetimes are heavily skewed: about a third of clouds live under 4 min, and 4 of 2,921 live longer than an hour (lifetime skew 3.6).
- Larger clouds live longer.

So a visible cumulus field changes noticeably over minutes. Small fragments come and go in a few minutes, and the big towers last tens of minutes. The ERA5 hourly fields carry the mesoscale evolution: cover building through the afternoon and the boundary layer deepening.

## Decision

1. **Two snapshots bracket the world clock.**
   - For world instant `t`, the field holds the hourly snapshots `A` (valid `t_a <= t`) and `B` (`t_b = t_a + 1 h`), with weight `w = (t - t_a) / (t_b - t_a)`.
   - `cl_column` reads both column sets and blends them per layer:
     - cover, water path, ice and wind linearly;
     - base and top linearly in height;
     - layer presence by cover, so a layer that exists in only one snapshot fades in or out by its cover.
   - All of this is per column and before the noise, so the calibration (cover offsets per snapshot, already in the column fields) still holds at `w = 0` and `w = 1`.
2. **Hour crossings are continuous.** When `t` passes `t_b`:
   - `B` becomes `A` (no upload).
   - The next hour is read and calibrated on a worker (ADR 0039 decision 3) and uploaded as the new `B`.
   - The rendered field is identical before and after the swap, because `w = 1` on old `B` equals `w = 0` on new `A`. No history reset, no re-bake of the whole clipmap: re-bake follows decision 5.
   - Until the new `B` arrives, `w` is held at 1 and the HUD shows the lag. This is the only non-deterministic moment, and headless runs wait for the load instead.
3. **Advection is continuous and a pure function of `t`.**
   - The noise displacement at a column is the time integral of its wind from a fixed epoch (00 UTC of the snapshot day), not `wind x (t - t_snap)`.
   - With winds linear in time between hours, the integral is exact and closed-form inside an hour: `D(t) = D_a + w_a tau + (w_b - w_a) tau^2 / (2 x 3600 s)`.
   - `D_a`, the integral up to `t_a`, is a per-column 2-vector summed on the CPU from the hourly winds when `A` is loaded, and uploaded with it.
   - This is Eulerian: the noise at a fixed column moves with the local wind. It is the same approximation as today, without the hourly jump.
4. **Cumulus life cycles.**
   - The cumulus noise cell at each octave gets a life phase from integer hashing of its cell index (rule 3): `phase = frac(hash(cell, octave) + t / T(octave))`.
   - The phase drives a smooth grow, mature, decay envelope on that cell's contribution to the coverage threshold. Hashing the phases uniformly keeps the mean cover across cells unchanged, so the calibration holds. This will be measured: cover vs ERA5 within the clouds-0012 tolerance.
   - `T(octave)` grows with cell size, following Dawe and Austin's size-lifetime relation. Starting values, to be measured against time-lapse photos:
     - 4 min at the 200 m octave;
     - 15 min at 1 km;
     - 40 min at the cell scale of 3 to 5 km.
   - The life cycle moves with the advected noise (decision 3), so a cloud grows and dies while it drifts.
5. **Derived products follow continuous time without resets.**
   - **Shadow map.** It rebuilds when cloud time changes (already true), over 64 frames. A world clock running faster than about 1 min per build would lag. Recorded as a known limit; the 0016b near cascade will rebuild faster.
   - **Clipmap bake.** It re-bakes levels whose content has aged by more than a level-dependent time: about a few seconds of world time near the camera, minutes for the coarse levels. This uses the existing planner's job queue; the age is added to the planner key.
   - **Sky ratio.** It already updates every 4 frames.
   - `set_field` stays for discrete jumps (date change, teleport in time).
6. **Hourly cumulus variants.** `pipeline/clouds/bl_cumulus.py` runs for every hour of a built day (`-blcu` per hour), so the Valley View profile has a cumulus field for each hour instead of only 21 UTC. Its PROVISIONAL cover and depth rules are unchanged by this ADR.
7. **App side.** The app passes the world instant and the clock rate, instead of `seconds_since_snapshot` derived from app time. It owns the background load of the next hour, through the same worker as the season loads (time-slider-0004).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Swap snapshots on the hour with `set_field` | Hourly snaps in cover and position, plus a history reset and re-bake every hour |
| Interpolate the decoded density volume between snapshots | Doubles the clipmap bake cost and memory, and the interpolated noise ghosts (two shapes crossfading) instead of evolving |
| Advect with `wind x (t - t_snap)` and blend the noise from both snapshots | Two noise lookups per sample (+60% march cost) and visible double images during the blend |
| 4D noise (time as a fourth noise axis) for life cycles | Every density sample needs 2x the fetches. Per-cell phases cost one hash per octave and keep the existing 3D textures |
| A cloud-resolving model (LES) at runtime | Far beyond the frame budget at the valley's scale. Revisit as an offline pre-pass that writes a time-varying field for a small region (what would have to be true: a 10 to 20 km LES per hour within the data pipeline's budget) |

## Consequences

- The cloud field becomes a pure function of (world instant, data). The same `--utc` gives the same clouds on any machine, and time-lapses are reproducible.
- `CloudField` holds two column texture sets plus the advection integral: about 2x the column memory (2 x 8 x 1440 x 721 x 4 x f16, about 133 MB, plus 8 MB). If that is too much, cropping to a regional window is the fallback.
- `cl_column` does 16 instead of 8 column fetches. These are per refetch, not per sample. Expected cost under 0.05 ms at the owner view; to be measured.
- The parameter block gets appended words: weight, epoch and life-cycle constants. ADR 0041's layout stays; both append.
- The orbit agent's cl_coverage (ADR 0041) and the life-cycle envelope both act on the coverage threshold. They compose as one product inside cl_coverage, agreed with that agent before building.

## How we would know we were wrong

- A time-lapse at 60x shows ghosting, pulsing (every cell in phase) or a visible beat at the hour. The per-cell hash or the blend is wrong.
- Cover over an hour drifts more than the clouds-0012 tolerance from the ERA5 hourly cover. The life cycle is not mean-preserving.
- Cloud motion in the time-lapse disagrees with the ERA5 wind at cloud level by more than 20% in speed or 20 deg in direction, measured by cross-correlating the shadow map between frames.
- The march or bake cost at the owner view rises more than 0.1 ms p99.
