---
id: snow-ice-0003
layer: snow-ice
title: Snow field swapped in place (ADR 0040)
status: deferred
owner:
branch:
claimed_at:
depends: [time-slider-0004]
metric: main-thread hitch per date change (apps/stw; layers/time-slider/tools/season_hitch.sh)
---

## Goal

Snow field load on any thread (the field type exists) and `set_field(gpu, field)` on the live snow pass; a missing field for the date keeps the old one and reports it (the app already does this).

## Context

ADR 0040 (accepted direction): season data is swapped in place instead of rebuilding the engine. time-slider-0004 measured a 2.2 s main-thread hitch per season change after caching and worker reads (L40S); the rest is whole-engine GPU set-up. Pattern to follow: `CloudState::set_field` (clouds-0016): swap, bump a generation so cached bind groups rebuild, one-shot reset of history. Deferred by the lead while this layer is moving fast: the owner of this layer reopens it.

## Acceptance criteria

- Half-day snow step with `--snow`: main-thread hitch under about 50 ms for this layer; step and back matches a fresh start.
- Load never touches the GPU; apply never blocks on file I/O.
