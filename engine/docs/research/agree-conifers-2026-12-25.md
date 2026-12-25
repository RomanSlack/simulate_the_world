# Do the conifer's forms agree? (agree-conifers, 2026-12-25)

**Version 1, 00:15: read from the code only. No number below was calculated or rendered yet.**
Base: foliage train d3962da8 (holds conifer-b 3af2b338). The calculation is in
`layers/trees-conifer/stand/src/agree.rs`; its results replace this version.

## Forms and ranges
| form | drawn by | range | next form comes in by |
|---|---|---|---|
| A needles | `shoots.slang`, many quads per shoot | to 17 to 24 m at 0.00107 rad per pixel, farther with a longer lens | one distance per tree, by its seed |
| B whole shoots | `shoots.slang`, one quad per shoot, fewer and larger with distance | to 420 to 300 m | per tree, all or nothing, `HANDOVER_M` (`pass.rs`) |
| C spires | `spires.slang` and the mapped branch of `stand.slang` | to a pixel of 3.5 to 6 m, or 30 to 120 m inside the map's edge (map about 11 km wide) | block by block |
| D stand | `stand.slang`: traced crowns from 0.5 to 1.2 px radius, statistics under that | beyond C | |
| E ground colour | terrain's June albedo; D is solved so that its mean is E at the reference sun, seen from above | orbit | |

So the near to spire change is at 300 to 420 m, not at 100 m. At 100 m only the sun map matters
(it ends at 205 to 250 m).

## What the forms share, and do not (read)
| quantity | B near | C spire | D stand |
|---|---|---|---|
| place, height, species | tree map | same tree | own lattice, other places |
| width, outline, base | `crown_dims`, `crown_radius` | same curve (a test compares the tables) | spheroid or cone of `Form` |
| needle colour | `specs()` in `shoots.rs`, per species | June crown fit x `NEEDLE_LIT` x hue | June crown fit, no `NEEDLE_LIT` |
| sun past the neighbours | sun map to 205 to 250 m, **nothing from there to 420 m** | traced | statistical |
| sky past the neighbours | **none** | `sky_open` | statistical |
| ground between crowns | as C past 250 m | the 30 m albedo, **which already holds the crowns**, then darkened again | solved without the crowns |
| snow on needles | white cap, up to full cover | half cover at most | half cover at most |

## Suspected faults, to be proven by the calculation
1. C to D: C's ground counts the crowns twice, so C should come out darker than D and E.
2. B to C: between 250 and 420 m near crowns get no shade from their neighbours, spires do.
3. `NEEDLE_LIT` lives in C only, so C's needles match neither B's nor D's by construction.
4. Snow: near crowns can turn fully white, spires and stand cannot.

`NEEDLE_CALIB` (`near.rs`) no longer reaches a drawn crown: broadleaf's pass skips the extra trees
and `shoots.slang` has its own colours. Do not tune it.
