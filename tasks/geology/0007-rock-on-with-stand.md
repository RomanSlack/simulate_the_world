---
id: geology-0007
layer: geology
title: Rock exposure on by default with --stand (Valley View profile)
status: review
owner: claude-agent-rock1
branch: geology/0007-rock-on-with-stand
claimed_at: 2026-12-12
depends: [geology-0005]
metric: owner-view rock pixels; vv014 and west stand gpu p99 (L40S)
---

## Goal

`--rock` was off by default even with `--stand`, although the flag's doc comment says "default on with `--stand`". In the reference photos (vv001, vv003, vv009) the light grey cliffs are the most visible feature of the Wasatch, and by default the owner view showed none. Make the code match the doc: `rock: args.rock.unwrap_or(args.stand.is_some())`; `--no-rock` turns it off.

## Acceptance

- Owner view A/B (rock vs `--no-rock`), gallery crop.
- vv014 and west stand frame and gpu p99 on the L40S, exclusive lock, clocks sampled.
- orbit_shots_check unchanged (no `--stand`, so rock stays off in orbit).

## Result (2026-12-12, L40S, exclusive lock, `--per-pass --warm 200`, two runs per arm)

| Arm | frame p50 | frame p99 | gpu p50 | gpu p99 | SM MHz p10 |
|---|---|---|---|---|---|
| vv014 rock (run 2) | 3.505 | 12.45 | 3.468 | 4.59 | 2493 |
| vv014 no-rock (run 2) | 3.191 | 54.83 | 3.159 | 4.30 | 2505 |
| west rock (run 2) | 2.999 | 5.75 | 2.960 | 4.19 | 2520 |
| west no-rock (run 2) | 2.557 | 58.87 | 2.531 | 12.30 | 735 |

- Run 1 had SM clock dips (p10 525 to 861 MHz) in three of four arms; run 2 is the cleaner one. Frame p99 is dominated by CPU or streaming hitches in both arms (frame p99 far above gpu p99), unrelated to rock.
- Clean rock cost from the per-pass timestamps (full clock): geology.rock 0.084 ms plus geology.rock_material 0.130 ms at vv014 (p99 0.086 + 0.133) and 0.084 + 0.273 ms at the west stand (p99 0.089 + 0.294). gpu p50 grows by 0.31 ms (vv014) and 0.43 ms (west), within the profile budget on the L40S (about 1.5x on the 4070).
- Owner view: 2.27% of pixels change over 4 DN, all on the range (rows 315 to 584): summits and upper faces grey. Still far less exposed cliff than vv001, vv003, vv009 show; the main gap is that sub-cell masks exist only on lidar height pages (geology-0006, terrain5).
