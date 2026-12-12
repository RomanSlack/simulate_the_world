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
