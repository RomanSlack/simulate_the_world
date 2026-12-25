# ADR 0302: Dust from wind and playas, seed fluff from a lattice in the air

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** atmosphere (`dust`, `motes`), apps/stw (one pass behind a switch), weather (may feed the front)

## Context

Three to five days a year a south wind ahead of a cold front fills the Salt Lake valley with playa dust; the worst reports
come just after the front. The engine's air knows one clean aerosol. Near the eye, June air beside cottonwoods carries
seed fluff that lights up against a low sun. Numbers and sources: [air-dust.md](../research/air/air-dust.md).

## Decision

1. **Dust is a state, not a setting.** `dust::at(Front)` is a pure function of the front's integer id, month, strongest
   south wind, hours since the wind shift, ground wetness and snow. Whether a wind lifts dust, and how much, follows the
   airport's counts for 1997 to 2025. No south wind above 7 m/s, wet ground or snow: exactly no dust.
2. **It enters through the shared aerosol slot** of ADR 0304 (`AtmosphereParams::extra`), folded with the clean air on the
   CPU. No shader changes, no cost, and today's air bit for bit when absent. Smoke and dust share the slot; the larger
   optical depth has it.
3. **Optics are measured here:** phase function and grey extinction from AERONET NEON_ONAQ dust days with the clean column
   removed, albedo from the Arizona sample of Di Biagio et al. (2019). Well mixed to 2.6 km, the median sounding.
4. **The app asks `dust::here`** with clock, place, height and wind. A steady wind has no front, so it gives the haze ahead
   of one. `STW_DUST=<visibility km>` forces a dust day, `STW_DUST=off` forbids it.
5. **Fluff is a lattice carried by the air** (`motes`, 4 m cells): place follows from an integer address and the clock.
   `STW_MOTES=<tufts per m3>` adds one pass of 4,096 small quads after TAA; without it there is no pass.
6. **Pollen grains are not drawn.** One is visible only within about an arm's length, before a dark background.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A second aerosol in the shaders | Exact with height, but every table and march pays for it on every clear day |
| Dust as another field in `weather.air` | Right for a dust wall with an edge; the regional haze belongs in sun, sky and distance alike |
| Dust drawn from a calendar | Would put dust into calm days |
| A particle buffer for fluff | Needs history; a clock jump would lose the pattern |

## Consequences

Direct sun, sky, distance and ground light change together on a dust day. The dust wall of a front has no edge: the whole
view fills at once. The fold has one phase function for all heights, so above the dust the sky around the sun is too
bright (numbers in air-dust.md). Fluff ignores shade: a tuft in the shadow of a tree is lit. In the first
pictures it cannot be seen by eye. It also has no habitat yet:
trees-broadleaf should give the distance to seeding cottonwoods before it can be on by default.

The first dust picture failed its own test: grey-blue haze, and probably too little light on the ground (43% of clear
air against a rough estimate of 60%). `STW_DUST` stays a test switch until a libRadtran comparison settles it.

## How we would know we were wrong

Dust under the default breeze or in more than about 5 days a year; blue dust; a dark hill still clear at the reported
visibility; fluff that jumps when the eye moves, or shines with the sun behind it.
- Open (air-sum, 2026-12-25): on the haze stirred to 3 km (ADR 0301) the fold error rises from 5.3% to 11.5% (limit 7%), so its test is ignored. Dust and fluff stay off by default; the first pictures of both failed.
