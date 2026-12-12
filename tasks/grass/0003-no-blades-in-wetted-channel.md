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
- `grass.place`: no change (3 interleaved exclusive runs, see Merge checks).
- Without `--rivers`: the mask is zero, so placement is unchanged by construction. Not measured bit for bit.
- Not done: the CPU check that no blade root lies inside the wetted width.

## Merge checks (lead request, 2026-12-12)

- **Timing:** `grass.place` at the bank view with `--rivers`, main vs branch interleaved 3 times, exclusive lock, L40S, SM clock at least 90% of peak in 64 to 81% of samples.
  - Branch p50 0.1680 / 0.1679 / 0.1680 ms, p99 0.1709 / 0.1710 / 0.1711.
  - Main p50 0.1680 / 0.1672 / 0.1675, p99 0.1711 / 0.1985 / 0.1699.
  - No cost change. The earlier +0.016 ms p99 was noise (main shows the same kind of outlier in run 2).
- **Owner view without `--rivers`:** not provable bit for bit with stills. Two runs of the same main binary already differ: 1.67 M px, at most 3 codes, over the whole frame including the sky, without clouds. Main vs branch differs by the same amount (1.13 M and 2.04 M px, at most 3 codes, the same share in the grass rows, 39 to 43%). So the branch is equal to main within the engine's run-to-run noise. Without rivers, the mask is all zero and the only shader change is one extra texture read per candidate.
- **Shared target dir:** found that path crates get the same artifact names across worktrees, so cargo's mtime check can keep another worktree's build. Both binaries here were built after touching their sources.
