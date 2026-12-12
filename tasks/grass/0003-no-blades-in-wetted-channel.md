---
id: grass-0003
layer: grass
title: No grass blades in the wetted channel (ADR 0033 point 2, water-rivers distance_to_water_m)
status: review
owner: claude-agent-rivers
branch: grass/0003-no-blades-in-wetted-channel
claimed_at: 2026-12-12
depends: [water-rivers-0004]
metric: rivers/grass_in_channel_share
---

## Goal

Grass blades grow in the creek bed and hide Big Cottonwood Creek from its bank (water-rivers-0004, gallery 2026-12-12/1400). Kill clump candidates whose ground point is in the wetted channel, using the published `stw_water_rivers::Rivers::distance_to_water_m` (ADR 0033 point 2). Off unless the app passes the river product (`--rivers`), so nothing changes until the grass owner accepts.

Drafted by water-rivers for the grass owner's review (no active grass agent, lead 2026-12-12).

## Acceptance criteria

- With `--rivers`: share of channel pixels covered by blades at the BCC bank view drops to the share from banks leaning over (measured from the coverage debug vs blade coverage), and no blade root inside the wetted width (CPU check on the mask).
- Without `--rivers`: grass output bit-identical (same clumps).
- `grass.place` cost change under 0.01 ms (L40S).

## Result (2026-12-12)

- Bank view: visible creek pixels 49,390 to 84,674 (+71%); 60 m above: 132,609 to 148,317 (+12%). Gallery 1403.
- `grass.place` p50 0.170 to 0.168 ms; p99 0.174 to 0.190 ms. One run each, so the p99 rise is over the 0.01 ms criterion and needs a repeat run.
- Without `--rivers`: the mask is zero, so placement is unchanged by construction. Not measured bit for bit.
- Not done: the CPU check that no blade root lies inside the wetted width.
