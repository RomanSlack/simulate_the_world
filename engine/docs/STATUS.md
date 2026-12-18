# Project status, 2026-12-17

## What runs on main

Checked against `67f81cb0`. [The Dive](../../README.md) runs from orbit to the ground. The [live app](../apps/stw/src/main.rs) combines measured terrain, atmosphere, celestial lighting, mountain shadows, exposure and lakes. A [world clock](decisions/0039-world-clock-and-season-controls.md) drives scene time. Stand mode enables mountain forests by default. Grass, nearby broadleaf trees, shrubs, clouds, snow, rivers and ground detail have separate switches. Microscopic plant geometry is still ahead.

The current target is [Valley View](goals/valley-view.md). See the [spring replay](research/natural-valley.md#spring-replay). Reconstruct the open valley, the bands of trees along water, the brush on the foothills and the snowy Wasatch skyline under a consistent sky. Use dated weather on a reconstructed landscape. Keep today's city out of the reference masks.

## Which work is in review

- [December 12 handoff](HANDOFF-2026-12-12.md) covers main and the 14 original WIP snapshots. That merge passed six orbit checks and two ground views. These are visual checks.
- [Wasatch review at 33622043](https://github.com/RomanSlack/simulate_the_world/tree/33622043c7cef0d6cbc68bfcfb6e00ecce63c41a) contains subsequent forest, grass, weather, flight and river work. Read its [December 13 handoff](https://github.com/RomanSlack/simulate_the_world/blob/33622043c7cef0d6cbc68bfcfb6e00ecce63c41a/docs/HANDOFF-2026-12-13.md) together with the [later journal](https://github.com/RomanSlack/simulate_the_world/blob/33622043c7cef0d6cbc68bfcfb6e00ecce63c41a/journal/2026-12-13.md). The branch advanced past the resume point in that handoff. Keep comparisons on a single revision.
- Check the actual pod state before use. Earlier handoffs describe different times. Preserve the volume and check the data inventory before any cleanup. The review worktree can use different terrain pages near Millcreek.

## Build and run

For a fresh project briefing, run `$amnesia` in Codex with the personal skill installed, or `/amnesia` in Claude. Both follow the [same checklist](../../.claude/commands/amnesia.md). In a fresh Codex installation, ask it to read and follow that file directly.

With the L40S already running and bootstrapped, use a dedicated worktree. [tools/remote](../tools/remote) builds on the pod and syncs results back. The remote executable stays in the pod's per-worktree target directory.

```sh
tools/remote nice -n 19 env CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=4 OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 cargo build --release -p stw-app
```

For the owner on the desktop, [tools/valley-view-live](../tools/valley-view-live) builds locally and opens the summer walk with grass, trees and clouds. Add `--shrubs` for the thicket pass. With a local release build, `target/release/stw` plays the Dive. Use `target/release/stw --scene fresh-snow --trees --grass --shrubs` for the December control without the launcher's automatic clouds. See [scene definitions](../apps/stw/scenes.toml) and [data requirements](../apps/stw/README.md). Check the loaded snapshot before evaluating the sky.

[CI](../../.github/workflows/ci.yml) builds, runs Clippy and tests without GPU or local datasets. There is no deployment step. Follow [AGENTS.md](../../AGENTS.md) for GPU locks, separate worktree targets and scheduled reference runs.

## What the performance evidence supports

Both profiles use 1920 by 1080 on the RTX 4070 SUPER. The Dive requires 10.0 ms p99. [Valley View](decisions/0019-valley-view-profile.md) allows 41.7 ms p99 on the walking path and aims for 33.3 ms.

The [initial engine benchmark](../bench/README.md) caught CPU stalls. [Terrain 0014](../layers/terrain/README.md) subsequently measured summit CPU p99 falling from 22.4 to 2.1 ms and GPU p99 at 2.82 ms on the reference desktop in use. That earlier configuration predates later passes. No current full-profile pass is established here. L40S runs and desktop HUD measurements cannot certify either gate.

## Integration checks

Before a change affecting the Dive merges, inspect live stills along the golden path and run `layers/atmosphere/tools/orbit_shots_check.py --stw target/release/stw DIR` under the shared GPU lock. Keep shader builds separate across worktrees. [The historical snapshot](https://github.com/RomanSlack/simulate_the_world/blob/44aabae6d3d47c693152e1d79d8041d091f3259a/docs/STATUS.md) preserves the December 11 pass costs, earlier bugs and lead tooling.
