---
id: time-slider-0004
layer: time-slider
title: Season data reload without a freeze (reuse the date-independent parts, load on a worker)
status: claimed
owner: claude-agent-tod1
branch: time-slider/0004-background-season
claimed_at: 2026-12-12
depends: [time-slider-0002]
metric: main-thread hitch when a date change lands (target under about 0.3 s; 5.7 s measured)
---

## Goal

Stepping days with `.` and `,` must not freeze the window.

## Context (measured 2026-12-12, L40S, one reload of 5.7 s)

Trees, grass and micro set-up 2.76 s (date-independent), stars plus cloud snapshot 1.39 s (snapshot 0.9 s), frame graph 0.47 s, surface pass plus lakes 0.45 s, rock and conifer stand 0.30 s, terrain pages 0.2 s.

## Plan (lead decision 2026-12-12: no unsafe Send wrapper)

1. Reuse everything date-independent across reloads (tree shapes, grass and micro set-up, stars, frame graph where possible).
2. Split the date-dependent work into a worker-thread 'load' producing plain Send data (cloud snapshot read and decode, albedo window, lake month, snow field), then a short main-thread 'apply'. Constructor changes in trees-broadleaf and clouds: list files and tell the lead first.

## Progress (2026-12-12)

- Finer profile: the 2.76 s block was the conifer archetype library (2.5 s, trees-conifer stand `library()`), not trees-broadleaf (0.04 s) or grass (0.06 s).
- Kept: `library()` grown once per process; cloud noise once per process; terrain and cloud snapshot read on a worker (`SeasonPreload`) while the old engine renders; a failed reload (no snow field) keeps the old data instead of panicking.
- Measured (`layers/time-slider/tools/season_hitch.sh`, L40S): main-thread hitch 2.2 to 2.3 s for day steps, a month jump and a snow step (was 5.7 s); worst frame 2.7 to 2.9 s.
- Next: clouds-only steps via `CloudState::set_field` once clouds-0016 is on main (expected about 0.1 s); the rest needs ADR 0043 (proposed).
- Clouds-only steps (2026-12-12, after clouds-0016 `set_field` landed): the worker's snapshot is uploaded and swapped into the live clouds, no engine rebuild. `season_hitch.sh` day steps: main thread 0.12 to 0.17 s per swap; worst frames around the swaps 167 and 217 ms (the 583 ms worst frame of the run is start-up). Month jumps and snow steps stay at about 2.2 s until ADR 0043's per-layer tasks.
