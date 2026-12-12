# 2026-12-12

- `967-terrain-0023-spin-residency.png`: terrain-0023, live engine offscreen replay of `spin.txt` on the L40S (pages v4 warm, `--no-near-shadows`): terrain residency CPU ms and near-eye missing per frame, terrain-0021 (red, evicting 16k to 19k at once) vs terrain-0023 (blue, eviction spread over frames).
- `934-clouds-0012-owner-view-rework-ab.jpg`: clouds-0012, **live engine** (L40S, owner view, heading 156, pitch 2, fov 40, auto exposure), sky crop. Top: main, which this branch now equals in cloud code. Then the rejected 97522bc (cells, early fade, paper-white), and two dropped variants: jittered skin samples (softer relief) and a lit-face floor 0.4.
