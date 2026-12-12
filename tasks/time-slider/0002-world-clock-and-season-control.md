---
id: time-slider-0002
layer: time-slider
title: One world clock and date with live controls; seasons driven by the date
status: claimed
owner: claude-agent-tod1
branch: time-slider/0002-world-clock
claimed_at: 2026-12-12
depends: [time-slider-0001]
metric: number of separate time and season switches (target 1 clock); date change applied live without restart
---

## Goal

A single world clock (instant and rate) that every dated layer reads, with simple owner controls in `apps/stw` (CLI flags and live keys: scrub time, step days and months, pause or run the clock), and seasons (albedo window, snow state, lake month, vegetation phenology) following the date instead of separate switches. Weather is out of scope except leaving room for it.

## Acceptance criteria

- ADR (Proposed) written, small, extending ADR 0020; built only after a human accepts it.
- After build: one `--utc` (or `--date`) sets everything dated; keys change time and date live; the HUD and startup log show the world date and each layer's data date and offset.

## Notes

- Today (2026-12-12): `--utc` sets the sun; `--snow` changes the date behind the user's back when `--utc` is absent; albedo season, lake month and the clouds snapshot are picked once at startup; T and G shift the time of day by 30 minutes and only the sky follows.

## Progress (2026-12-12, claude-agent-tod1)

Built on branch `time-slider/0002-world-clock` after the lead accepted ADR 0039:
- `apps/stw/src/clock.rs`: `WorldClock` (instant + rate), calendar steps, US Mountain time, named moments solved from the ephemeris (sunset at the owner pose 2012-06-25 = 21:02 MDT, published 21:03), the scenes file.
- CLI `--date`, `--at`, `--clock-rate`, `--scene` (`apps/stw/scenes.toml`); keys T/G, Shift, `.`/`,`, R, 1 to 7, also mapped in `--input-script`. Key help printed at startup and in the HUD; `tools/valley-view-live` prints it and now always rebuilds.
- Season data (albedo window, lake month, snow half-day, cloud snapshot) follows the date: a changed key rebuilds the engine for the new date after 0.8 s of quiet. **The rebuild is synchronous: 5.4 s on the L40S** (ADR 0039 asked for a background load; a worker-thread build needs `GpuContext` shared through `Arc` across the app: follow-up).
- Not done: cloud advection from `t - t_snapshot` (the clouds drift at the clock rate when it runs faster than real time instead).
