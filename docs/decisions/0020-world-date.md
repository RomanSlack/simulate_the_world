# ADR 0020: One world date for every dated layer; snow follows it from measured data

**Status:** Accepted (2026-12-12, lead under owner delegation)
**Date:** 2026-12-11
**Affects:** `apps/stw` (owner of the world clock today), `core-coords` (`SimTime`), `celestial` (sun, moon, stars), `clouds` (weather snapshot), `terrain` (albedo pages), `ecology` (phenology, land composite), `snow-ice` (new), `atmosphere` (regional ground albedo, ADR 0016), `water-lakes` (seasonal level, ADR 0004 amendment), `bench` (paths and references carry a date)

## Context

The world has no consistent date. On 2026-12-11 four inputs each carried their own:

| Input | Date it shows | Where |
|---|---|---|
| Sun, moon, stars | 2026-10-01 22:30 UTC, or `--utc` | `apps/stw/src/engine.rs` |
| Clouds | ERA5 2012-06-25 18 UTC | `clouds` snapshot `era5-2012-06-25T18` |
| Land albedo | MODIS MCD43A4 NBAR, median of the snow-free 16-day windows centred on day 266 and 282 (23 Sep to 9 Oct) of 2019 to 2023 | `terrain` albedo pages v1 |
| Climate baseline | 1991 to 2020 normals | ADR 0004 |

A fresh snowfall is a dated event: the owner watched snow fall on the Wasatch on 2026-12-11 and wants the Dive to show it. The Valley View goal (docs/goals/valley-view.md) needs the opposite: 2012-06-25 21:00 UTC, a clear summer afternoon, with snow patches on the high peaks only if the measured data shows them. Both must run from the same engine.

Measured facts from snow-ice-0001 (`layers/snow-ice/README.md`, `experiments.jsonl`):
- SNODAS (1 km, daily, 2003 to today, anonymous) shows **no snow anywhere in the Wasatch on 2026-10-01**: the default Dive date and the snow-free fall albedo agree today by luck, not by design.
- 2026-12-05/06 storm: 6 to 7 cm on the valley floor, SNODAS SWE 75 mm mean over the central Wasatch; MODIS Aqua on 2026-12-07 is 52% clear over the Dive area.
- 2012-06-25: SNODAS has snow in 3 of about 6,000 1 km cells of the Dive area (up to 44 cm, high cirques); MODIS sees 0.7% cover. 2012 was a record low snow year in Utah, so the Valley View has almost no snow on the peaks, and the data says so.
- The terrain albedo composite was built snow-free on purpose (NDSI > 0.4 samples dropped; snow kept only where every date was snow, 657,047 global level-11 cells: ice sheets and glaciers). So snow from `snow-ice` composited over it does not double count seasonal snow. Where the background already is permanent snow, the composite `(1 - c) bg + c snow` is idempotent (bg about equals snow), so it does not double count there either.

## Decision

1. **One world date.** The engine has exactly one world instant, a `core-coords` `SimTime` (UTC on the command line: `--utc`). Every layer whose content depends on the date reads it from there and from nowhere else. No layer keeps its own date constant.
2. **Each dated layer maps the world date to its data and reports the offset.** Three kinds:
   - *Computed* (sun, moon, stars, tides later): exact at the instant.
   - *Measured snapshots* (clouds from ERA5, snow from SNODAS/MODIS/IMS): the layer uses the snapshot built for the instant, or the nearest one within a stated tolerance (snow: 12 h; clouds: 3 h proposed), and logs the offset at startup. Outside the tolerance it fails loudly (or, behind an explicit flag, falls back to its climatology) and never silently uses another date. Snapshots are built by `pipeline/` per instant into `$STW_DATA`.
   - *Climatological* (ecology phenology, lake level, the land albedo background): evaluated at the day of year of the world date over the ADR 0004 epoch. A dated weather event (a storm, a cloud field) is one realization of that climate, so it is allowed on top of the Natural Present baseline.
3. **Background albedo stays snow-free; snow comes only from `snow-ice`.** `terrain`'s albedo pages are the snow-free surface; `snow-ice` publishes cover, depth and age per place for the world date, and the composite is `(1 - s_vis) A_land + s_vis A_snow` (ecology README "Land surface colour from orbit"). The pages become **seasonal**: snow-free composites per 16-day window of the year (the build already selects windows by day of year; the default is the window containing the world date). Until then the v1 fall composite is used for every date and the mismatch is logged. For the Valley View (day 177) that means fall-brown instead of early-summer green on the valley floor: a known error, `terrain` task to add the day 161 to 193 window. For the December snow scene (day 341) the snow covers most of the mismatch; the bare valley cells still show the fall colour.
4. **Scenes are named world dates**, not flags that change the date behind the user's back: the Valley View is 2012-06-25T21:00; the fresh-snow scene is 2026-12-07T20:30 (13:30 MST, the Aqua overpass, the first clear day after the storm; the 2026-12-11 snowfall the owner watched can be built the same way once SNODAS and MODIS for 12 and 13 December are published). The default Dive stays 2026-10-01T22:30 until the owner picks. `apps/stw --snow` without `--utc` sets the world date to the fresh-snow scene, because the default date has no snow; with `--utc` it uses that date.
5. **What the app prints at startup:** the world date and, per dated input, the date it actually shows and the offset. A mismatch above tolerance is a warning in the HUD.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A climatological snow line by day of year (no dated data) | A fresh snowfall is not a climatology: the owner asked for the storm he saw. Kept as the fallback for dates without data (SNODAS 2003 to 2026 median by day of year) |
| Each layer keeps its own representative date | The state today. Sun from October, clouds from June and albedo from fall in one frame cannot be judged against a photo of any real day |
| Date the whole world to one real day, including ecology and lake | Conflicts with ADR 0004 (un-humaned Natural Present): present-day vegetation and lake level are human-shaped. Weather is the only part that has to be dated |
| Snow-including albedo composite for winter dates (MODIS NBAR of that day) | Double counts snow with `snow-ice`, mixes cloud gaps and present-day land cover, and cannot refine below 500 m consistently |
| Per-layer `--date` flags | Lets the user build an inconsistent world again |

## Consequences

- `clouds` needs a snapshot per scene: 2012-06-25T21 (Valley View, clouds-0012) and one for 2026-12-07 (a December snapshot, not started).
- `terrain` albedo build gains a window parameter (seasonal pages, v2); the app selects the window from the world date.
- `snow-ice` fields exist for 2026-12-07T20:30 and 2012-06-25T21:00 (`$STW_DATA/derived/snow-ice/field/v1/`). Any other date is one pipeline run (about 2 minutes).
- `bench` paths and reference photo sets record the world date they are judged at; a reference photo of December snow is never compared with a June render.
- Changing the date at runtime (T and G keys shift the time of day) keeps the snow field loaded at startup; a date change of more than the tolerance needs a reload (not built).

## How we would know we were wrong

- Users or the owner want a date for which no measured snapshot exists often enough that the climatology fallback dominates: then make the climatological path the default and measured days the exception.
- The snow-free background plus `snow-ice` composite disagrees with MODIS NBAR on snowy days by more than the snow-free composite does on snow-free days (measure: `snow-ice/composite_err`, not yet built).
- A dated cloud field and a dated snow field of different days cannot be told apart by the owner, so the tolerance machinery costs more than it buys.
