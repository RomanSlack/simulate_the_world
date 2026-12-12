---
id: trees-conifer-0035
layer: trees-conifer
title: Stand leaf-off date applied in place (ADR 0043)
status: deferred
owner:
branch:
claimed_at:
depends: [time-slider-0004]
metric: main-thread hitch per date change (apps/stw; layers/time-slider/tools/season_hitch.sh)
---

## Goal

`LeafState::for_date(utc)` (plain data) and a setter on the live stand so the deciduous leaf-off cover follows the world date without an engine rebuild.

## Context

ADR 0043 (accepted direction): season data is swapped in place instead of rebuilding the engine. time-slider-0004 measured a 2.2 s main-thread hitch per season change after caching and worker reads (L40S); the rest is whole-engine GPU set-up. Pattern to follow: `CloudState::set_field` (clouds-0016): swap, bump a generation so cached bind groups rebuild, one-shot reset of history. Deferred by the lead while this layer is moving fast: the owner of this layer reopens it.

## Acceptance criteria

- Date step across the leaf-off change: main-thread hitch under about 50 ms for this layer; step and back matches a fresh start.
- Load never touches the GPU; apply never blocks on file I/O.
