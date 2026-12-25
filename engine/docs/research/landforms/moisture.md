# One wetness for bare ground (lane bind-moisture, hash stream 51)

Code: `layers/terrain/src/landforms/moisture.rs` and its shader twin `layers/terrain/shaders/landforms/moisture.slang` (all but `patch`, `fringe`, `apart`). Not wired. Nothing here was rendered.

## Definition
Wetness `s` is the share of the pores of the top centimetre that holds water, 0 to 1. The engine has no such number
today: most places store how much they darken, some store "plants find water here". These are three quantities:

1. **Climate moisture** (seasons): which plants grow. Ecology, slope cover, soil window. Stays theirs, but is the coarse mean of 2 on a dry day.
2. **Surface wetness `s`** (hours): this file. Weather, melt and climate set the coarse mean `m`; the ground spreads it.
3. **Darkness `d(s)`** (optics): derived, never stored. `d = 1 - exp(-7.5 s)`, normalised to 1 at `s = 1`.

## Every place that computes its own (00:36, base 85676b07; lanes at the tips named)
| place | what | full darkening |
|---|---|---|
| `apps/stw/src/engine.rs:644` `wet_ground` | live weather, darkness in time, 3 s up and 38 s down | |
| `apps/stw/shaders/app.slang:1096-1111` | rain on soil, spread by `chip_plane` basins (mean not kept) | soil 48%, rock 35% |
| `apps/stw/shaders/app.slang:1153-1158`, `engine.rs:1813` | melt, uniform over the picture | 32% |
| `apps/stw/src/runoff.rs:130,199`, `runoff.slang:29-30` | runoff grid | soil 53%, rock 38% |
| `apps/stw/shaders/blocks.slang:161-171` | blocks at water | 34 to 44% and 52% (60% on water-edge-b2, water-snow, weather) |
| `layers/water-lakes/shaders/lakes.slang:449-455` | lake rim, 11 to 18 cm | 52% |
| `layers/snow-ice/src/storm.rs:20,71` `damp` | storm melt, 5 h drying | |
| `layers/ecology/src/alpine.rs:188` `wet` | slope and height against 40 m (climate) | |
| `layers/ecology/src/landcover.rs:24-104` moisture, `materials/src/lib.rs:301-320` | community and channels (climate) | |
| `layers/materials/shaders/include/steppe.slang:451-455` `damp` | landcover plus two octaves of noise | plants only |
| `layers/grass/shaders/grass.slang:1908-1928` `wet` | convergence of the normals over 70 m | plants only |
| `layers/grass/src/lib.rs:741`, `812` `build_wet` | bank height, water mask | plants only |
| `layers/trees-broadleaf/shaders/broadleaf.slang:871-877` | bark at the root collar | up to 54% |
| soil ed76b52a `soil_gen.slang:515-516`, `soil.rs:38` | soil map moisture, hollows and cracks | 58 / 62 / 65% |
| slopes-b2 32508569 `geology/src/soil.rs:174,257`, `ground_shares.slang:32` | drained cells and sun load (climate) | plants only |
| slopes, rock-mapping `slope_cover.slang:96-99` | drainage, aspect, noise (climate) | plants only |
| moss bc87ea68 `rock.slang:253`, `crust.slang:70-88` | drainage times hollow | crusts only |
| water-edge-b2 fabb158d `rivers.slang:161,319,441`, `shore.slang:497,583-615` | bank fringe 6 to 20 cm, shore band | 42%, about 50% |
| water-snow 0d1daec6 `rivers.slang:163,380,423,508` | bank fringe, collar on stones | 42 to 55% |
| weather 47e8e217 `rivers.slang:533-543,821`, `app.slang:1112-1122`, `day.rs:76` | bank, slower drying at 8 m, storm of the day | 40% |

audit-worldstate changes no wetness. audit-snow (06c143cf) makes the melted-out side stop halving the snow's own wetness: snow, not
ground. shade-truth touches clouds only. optics publishes dry and moist soil colours, used here.

## The spread
Four normal scores of the place against its 300 m surroundings, positive is wetter: drainage ln(a / tan b), shade, hollow
(below the 10 m mean), patch (hashed noise at 4.8, 1.2, 0.3 m). Their weighted sum has rank `u`, uniform in 0 to 1, and

    s = m + b (u^((1-m)/m) - m)

The mean of `u^k` is `1/(1+k) = m`, so the mean is kept for every `b` with no clamp. `b` is the measured deviation over that of the power, at most 0.9. Dry ground gets few wet hollows, wet ground few dry ribs.
Springs under ledges need no list of their own: the foot of a ledge is a hollow, and drainage finds the ones with water behind them.
Creek edges and ground below melting snow are `sources`: held full, with their share taken out of `m` first.
`spread` also returns the mean darkness of a pixel (5 point Gauss and Hermite over what the pixel does not resolve): `d` is
curved, so a coarse level that darkens by `d(m)` is darker than its own detail. **Coarse levels must use the returned darkness.**

## Numbers
| number | value | kind |
|---|---|---|
| shares of variance, wet ground: drainage 0.57, sun 0.125 | R2 0.50 and 0.61 together, 27 Sept 1995, error variance 2.9 taken out | derived from Western et al. 1999 |
| dry ground: drainage 0.105, sun 0.185, rest 0.71 | sun 14%, 22% together, 0.7 of 2.4 after error | derived, same |
| deviation over 300 m = 0.88 m exp(-2.94 m) | surface readings: peak at a mean of 0.17 by volume, 0.036 over 2.5 m, 0.071 over 50 km | derived from the abstract of Famiglietti et al. 2008, pores 50%; its table was not opened. 10% more at the peak than on average is an estimate |
| the same against 8 wet surveys of Tarrawarra, not used above | 9% too wide on average, worst 54% (13 April, after rain) | check; pores 55% there is an estimate |
| rest split evenly in hollow and patch | none | **estimate** |
| visible fall is over at 20% water by volume | Lobell and Asner 2002, read in Hick et al. 2026, who confirm it on 28 soils | measured; 7.5 is derived with 50% pores |
| soil: wet = dry^1.67 (valley), 1.28 (foothill, mountain), 1.41 (sand) | 37 local soils' dry and moist Munsell colours; Angstrom's sand 0.182 to 0.091 and mould 0.141 to 0.084 | fitted to measured, within 10% per channel |
| rock: wet = 0.525 r / (1 - 0.475 r) | Lekner and Dorf 1988; 0.20 becomes 0.116 | theory. No measured wet rock found. Rough volcanic grains lost 35%, smooth black sand nothing (Zhang and Voss 2006) |
| film thresholds, fringe heights by ground | none | **estimate** |

Not opened: Lobell and Asner's own text (publisher closed), Twomey et al. 1986 (abstract only). Lekner and Dorf was read as a
transcript whose equations were partly garbled; 0.475, (1) and the Angstrom table were legible.

Sources: Western et al. 1999 (WRR 35, minerva-access.unimelb.edu.au), Famiglietti et al. 2008 (ntrs.nasa.gov/citations/20080023356), Hick et al. 2026 (doi 10.1111/ejss.70319), Lekner and
Dorf 1988 (fermatslibrary.com/s/why-some-things-are-darker-when-wet), Zhang and Voss 2006 (Applied Optics 45, 8753).

## Cost per call
`spread`: 5 exp + 5 pow for the rank and its power, 5 exp for darkness, no hash. `patch`: 12 hashes. Estimate from the code, not timed.
Drainage, shade and hollow scores belong in a window texture (slopes `drainage.rs`, 19 m cells, already holds area).

## On lidar (1 m from the 0.5 m tiles, one mean per 1 km tile, edge 150 m left out)
Mean of `s` that came out, scores as (value - local mean) / deviation, and in brackets with rank-shaped scores:

| tile | m 0.05 | m 0.12 | m 0.30 | m 0.60 | drainage and hollow correlate |
|---|---|---|---|---|---|
| foothill_432_4480 | 0.049 (0.051) | 0.113 (0.119) | 0.287 (0.295) | 0.590 (0.595) | 0.62 |
| steep_mountain_433_4499 | 0.048 (0.049) | 0.113 (0.118) | 0.293 | 0.597 | 0.34 |
| valley_floor_422_4434 | 0.046 (0.048) | 0.112 (0.116) | 0.297 (0.297) | 0.603 | 0.13 |

So the mean is kept within 9% on dry ground and 4% above 0.3; with rank-shaped scores within 4%. The rest is the skew of ln(a / tan b): a fixed curve
over the score, or ranks at build time, takes it out. The correlation of drainage and hollow (10 m cells) must be removed first (`apart`): it is
real, and it differs by ground, so the window has to carry it. 100 m blocks run from 0.085 to 0.162 at m 0.12: that is the pattern, not an error.
Picture (hillshade, m 0.05, m 0.30, foothill soil): `/home/roman/stw-swarm-scratch/live6/bind-moisture-01.jpg`, row 1 and 3; row 2 is an empty tile.
At m 0.05 gully floors and shaded sides darken and the rest stays pale; at 0.30 nearly all is dark and only patches show. Fits the measured law.

## Tried
- Breadth fitted to the 30 cm surveys of Tarrawarra times an estimated 2 for the skin: worked, but the driest tenth never fell below 82% of the mean. Replaced by the surface readings.
- Hollow as height over a 5 m blur: correlates 0.73 with drainage in gullied foothills. Below the 10 m cell mean: 0.62. Hence `apart`.
- First steep tile (449_4450) was 84% empty. Its numbers are thrown away.
- Mutation check: 12 wrong values, 11 caught at once; "darkness of the mean" was not, a line in `limits_and_order` now catches it.

## What is missing
Not wired, not rendered. The shader has no `patch` (it needs `site.slang`). Nobody has measured the tests' assumption that ground here behaves like pasture near Melbourne (shares) and in Oklahoma and
Iowa (deviation). Test: two dates of Sentinel-1 or a drone picture after rain over one foothill, against the scores.

Shader twin: compiled by slangc 2026.23.1 to C++ and compared with the Rust function on 200 000 random places (all ten grounds, m of 0 and 1
included): largest difference 4e-6 in wetness, 6e-6 in roughness, 1e-7 in colour. It compiles to SPIR-V; it has not run on a card.
