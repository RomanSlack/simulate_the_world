---
id: terrain-0037
layer: terrain
title: Land albedo window swapped in place (ADR 0040)
status: deferred
owner:
branch:
claimed_at:
depends: [time-slider-0004]
metric: main-thread hitch per date change (apps/stw; layers/time-slider/tools/season_hitch.sh)
---

## Goal

`AlbedoWindow::load(doy)` (plain data, any thread) and `set_albedo(gpu, window)` on the live terrain: pages generated with the old albedo refresh through the page upload budget without a visible sweep.

## Context

ADR 0040 (accepted direction): season data is swapped in place instead of rebuilding the engine. time-slider-0004 measured a 2.2 s main-thread hitch per season change after caching and worker reads (L40S); the rest is whole-engine GPU set-up. Pattern to follow: `CloudState::set_field` (clouds-0016): swap, bump a generation so cached bind groups rebuild, one-shot reset of history. Deferred by the lead while this layer is moving fast: the owner of this layer reopens it.

## Acceptance criteria

- Month jump at the owner pose: main-thread hitch under about 50 ms for this layer; after a month step and back, the frame matches a fresh start (discrete decisions bit-identical).
- Load never touches the GPU; apply never blocks on file I/O.
