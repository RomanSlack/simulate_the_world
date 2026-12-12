---
id: water-rivers-0007
layer: water-rivers
title: Natural valley-floor courses: piped creeks and Jordan meanders from GLO plats
status: open
owner:
branch:
claimed_at:
depends: [water-rivers-0001]
metric: rivers.network_match_m
---

## Goal

v1 routes the piped creeks (City, Red Butte, Emigration, Parleys downtown) over inpainted terrain and keeps the Jordan's present course. Check both against the 1856 GLO survey plats and the 1890s USGS 1:125k sheets; restore straightened Jordan reaches with a meander generator (wavelength 10 to 14 widths, bend radius 2 to 3 widths) and add oxbows and beaver-dam marsh where the plats show them. Coordinate with `data-pipeline` (un-humaning) and `water-lakes` (marsh).

## Acceptance criteria

- Distance from historical courses (digitized from plats) to the network reported per creek.
- Jordan sinuosity per reach before and after, against the plats.
