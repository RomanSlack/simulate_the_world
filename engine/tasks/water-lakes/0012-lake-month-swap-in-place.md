---
id: water-lakes-0012
layer: water-lakes
title: Lake month raster swapped in place (ADR 0043)
status: deferred
owner:
branch:
claimed_at:
depends: [time-slider-0004]
metric: main-thread hitch per date change (apps/stw; layers/time-slider/tools/season_hitch.sh)
---

## Goal

`MonthRaster::load(month)` (plain data, any thread) and `set_month(gpu, raster)` on the live lakes pass, invalidating its own caches.

## Context

ADR 0043 (accepted direction): season data is swapped in place instead of rebuilding the engine. time-slider-0004 measured a 2.2 s main-thread hitch per season change after caching and worker reads (L40S); the rest is whole-engine GPU set-up. Pattern to follow: `CloudState::set_field` (clouds-0016): swap, bump a generation so cached bind groups rebuild, one-shot reset of history. Deferred by the lead while this layer is moving fast: the owner of this layer reopens it.

## Acceptance criteria

- Month jump: main-thread hitch under about 50 ms for this layer; month step and back matches a fresh start.
- Load never touches the GPU; apply never blocks on file I/O.
