# ADR 0040: Season data swapped in place, not by rebuilding the engine

**Status:** Accepted (lead, under owner delegation, 2026-12-12: direction accepted; the per-layer steps are deferred tasks terrain-0037, water-lakes-0012, snow-ice-0003, trees-conifer-0035; month jumps and snow steps at about 2.2 s are acceptable meanwhile)
**Date:** 2026-12-12
**Affects:** terrain (land albedo), water-lakes (lake month), snow-ice (snow field), trees-conifer stand (leaf-off date), clouds (already has `CloudState::set_field`), apps/stw

## Context

ADR 0039 makes every dated input follow the world date. Today a date step that changes the season data (albedo window, lake month, snow half-day, cloud snapshot) rebuilds the whole engine. Measured on the L40S (time-slider-0004, `layers/time-slider/tools/season_hitch.sh`, owner pose, live replay path):

| Session step | Before 0004 | After the conifer cache and the worker read |
|---|---|---|
| Day step near 2012-06-25 (only the cloud snapshot changes) | 5.7 s freeze | 2.2 to 2.3 s main-thread build, worst frame 2.9 s |
| Month jump (albedo window and lake month change) | 5.7 to 9.2 s | 2.3 s, worst frame 2.8 s |
| Snow date step (`--snow`, snow field half-day) | 5 to 6 s | 2.2 s (0.9 s when the date has no field and the old data is kept) |

The remaining 2.2 s is creating a whole engine's GPU objects (pipelines, frame graph, terrain GPU, celestial pass), not data. The day-step case will fall to about 0.1 s once `CloudState::set_field` (clouds-0016) lands, because only the cloud field changes. Month jumps and snow steps will not: they change data that four other layers bake into objects built once at start-up. The target is under about 0.3 s of main-thread hitch per date change.

## Decision

Each layer whose data depends on the world date publishes a pair:

1. **Load (any thread):** a plain-data value built from the date, `Send`, no GPU objects. Examples: `terrain::AlbedoWindow::load(doy)`, `water_lakes::MonthRaster::load(month)`, `snow_ice::SnowField::load(utc)` (exists as the field type), `trees_conifer_stand::LeafState::for_date(utc)`.
2. **Apply (render thread, bounded):** `set_*(gpu, value)` on the live pass or shared state, uploading only what changed, then invalidating its own caches (bind groups, history, baked pages) the way `CloudState::set_field` does (field generation bump plus one-shot reset).

`apps/stw` keeps one engine for the whole run: on a season-key change it runs every load on a worker thread, then applies them on the render thread in one frame (or spread over a few frames if one apply is large). Rules for apply:

- At most about 50 ms per layer on the reference machine; larger uploads stream (for example terrain albedo through the existing page upload budget, so pages refresh over a few frames instead of all at once).
- Apply never blocks on file I/O.
- A failed load (no snow field for that date) keeps the old data and reports it; it never tears down the engine.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Rebuild the engine on a worker thread | `Engine` and about 12 layers hold `Rc` state; an `unsafe impl Send` wrapper was rejected by the lead (an invariant any layer could silently break, failure is a data race) |
| `Rc` to `Arc` across all layers, then build off-thread | Touches about 12 layers for a still-large GPU build (2.2 s of pipeline and resource creation competes with rendering); peak memory stays two engines |
| Keep the rebuild, cache more date-independent parts | Done where cheap (conifer library 2.5 s, cloud noise, worker read 0.9 s); what is left is GPU object creation, which caching across engines would need per-layer hooks anyway |
| Accept the 2.2 s hitch | The owner scrubs days with `.` and `,`; a two-second freeze per month boundary or snow step is the first thing he hits |

## Consequences

- Four layers gain a small load/apply API and must invalidate their own caches correctly; each is a separate task owned by that layer's agent (terrain albedo with the rock-relief agent, lakes with the lakes agent, snow with the snow agent, stand leaf-off with the conifer agent).
- `apps/stw` drops its engine rebuild and its two-engines peak memory.
- Continuous time (clouds evolving with the clock, leaf-off ramps) can use the same apply path with small, frequent values.
- Terrain albedo is the largest: pages already generated with the old albedo must be regenerated (or re-tinted) without a visible sweep; the page upload budget bounds the hitch but the change becomes visible over several frames.

## How we would know we were wrong

- An apply that cannot be bounded under about 50 ms without a visible multi-frame transition the owner dislikes (then a cross-fade or a rebuild-behind-a-fade is the fallback).
- Layers drift: a pass that caches date data outside its `set_*` path shows the old season after a step (test: step a month and back, the frame must match a fresh start bit for bit in discrete decisions, within tolerance in continuous values).
