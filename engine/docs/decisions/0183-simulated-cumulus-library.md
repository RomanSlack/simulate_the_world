# ADR 0183: Cumulus from our own convection simulation, kept as a small library of cloud water

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `clouds` (density of the low and middle cumulus layers, one 3D texture, tools), data under `$STW_DATA/derived/clouds`

## Context

Cumulus built from an outline (ADR 0098) read as separate solid objects: eggs, bells and blocks with one smooth edge each (critic notes 2026-12-24, fault 6). Real fair weather cumulus is the condensed part of turbulent thermals: a shared flat base, many heads of different age, torn sides, gaps, and small remains around a group. A formula has to imitate each of these. A simulation gives them together.

## Decision

1. **Solver** (`layers/clouds/tools/cumulus-les/les.py`). Anelastic flow on a staggered grid, 256 x 256 x 128 cells of 40 m (10.2 x 10.2 x 5.1 km), periodic sides. Liquid water potential temperature and total water are carried, cloud water follows from saturation adjustment, no rain. Fifth order upwind-biased fluxes are the only subgrid model. Third order Runge-Kutta (Wicker and Skamarock 2002). Pressure by FFT and vertical eigenvectors.
2. **Forcing.** The Salt Lake City radiosonde of 2012-07-08 00 UTC (KSLC, 72572, Iowa Environmental Mesonet RAOB archive), half its wind shear, 280 W/m2 sensible and 120 W/m2 latent heat with warm spots placed by integer hashing. One change to the measurement: the mixed layer holds 8.4 g/kg of vapour, not 7.1, which lowers cloud base from 4.3 km to 3.7 to 4.0 km in the runs. The brief asked for 3.5 km.
3. **Library** (`library.py`). Clouds are followed for 14 minutes. Each gives 8 ages, 2 minutes apart, of 64 x 64 x 48 voxels of 50 m, as the square root of water in 8 bits. The present file has 12 clouds, 18.9 MB: 7 from a second run (192 x 192 x 112 cells) under an added 3 K inversion at 4,950 m, lower and wider, and 5 taller ones from the first run (`join.py`). The brick follows the cloud, and clouds that do not fit are left out.
4. **Placement** (`cl_library_sigma`). Each cell of a 4096 x 4096 lattice per cube face (about 2 km) holds one cloud at most. Integer hashing gives place, turn, mirror, size (0.8 to 1.2), library entry and birth time. When a cloud's life ends the cell draws a new one. A cloud lives only where the existing 8 and 4 km coverage field is above its threshold at the cloud's own centre. Weakly fed, young and old clouds are eroded, not faded.
5. **Joining.** Water of all neighbours is added before the edge is drawn, over one base height, so that clouds merge.
6. **Detail** below the solver's resolution: the existing 200 to 12.5 m puff octaves move the edge, only where there is an edge and not at the flat base.
7. Used only with `STW_CLOUD_LIBRARY=1` (or a file path) until judged. March and light stay as they are.

**The data is not in git.** `layers/clouds/tools/cumulus-les/build.sh WORK_DIR` rebuilds it. The flow is chaotic and runs in f32 on a GPU, so another card gives other clouds of the same kind. The built file is therefore the data product, like the calibration tables, and `library.sha256` names the one the present file. The 5 clouds of the first run were cut before the last change of the smoothing and clouds choice in `library.py`, so the script gives slightly softer ones, and possibly other ones. It has not been run from start to end. The judged pictures used an earlier file of 10 clouds (sha256 10fc3f51..., pod 4 only).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Puffs pushed from an outline (ADR 0098) | One edge per cloud, reads as an object |
| Entraining plumes from formulas (ADR 0169, lane `clouds-b2`) | Developed beside this one, compare by picture |
| Run the solver live | 160 to 850 ms per 1.5 s step on a shared card. Not yet |
| One large periodic field instead of single clouds | No control of cover by the weather snapshot, visible repeat every 10 km |

## Consequences

- Clouds have real life cycles, and shapes come from physics instead of tuning.
- Up to nine lattice cells are tested per density sample. See the measured cost in the layer README.
- Cells at the rim of a cube face hold no cloud: a clear strip about 5 km wide along the 12 edges, one of them some 240 km north of Salt Lake City. Not yet solved: neighbours across the edge.
- The f64 CPU density has no library yet, so the parity test covers the old shape only.
- Existence of a cloud compares a hash with a filtered noise value, so it can differ between machines for a cloud at its threshold, where it has zero size.
- Mean cover follows the coverage field only roughly. It is not yet calibrated to the snapshot.

## How we would know we were wrong

- A blind reviewer prefers the older clouds at owner, owner-lowsun or valley-trees.
- The same cloud is recognised twice in one wide view.
- `clouds.march` costs more than 1.5 times the present density at the same pose.

## State on 2026-12-25, 01:35

- Blind verdicts with the 10 cloud library: owner won by a small margin, owner-lowsun lost clearly. So it stays off by default.
- After that: flat base, thicker skin threshold, less 200 m detail, lower and wider clouds. That version compiles (stw-app, clippy clean on stw-clouds) but was never rendered or judged.
- Known fault of the solver setup (measured by lane `port-clouds`): the damping starts 1,600 m above cloud base, inside the tall clouds, and presses their tops flat. Use `--nz 168` for the next first run.
- Not known: cost, parity of the merged shaders, behaviour in motion and across the change of ages, agreement of near and far optical depth (`examples/agree.rs`).
