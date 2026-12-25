# ADR 0191: Plants answer the wind as damped oscillators, in closed form

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** plant-motion, wind (one more row, one more way to read the field), grass, shrubs, trees-broadleaf, trees-conifer. Builds on ADR 0100: the field itself does not change.

## Context

With ADR 0100 every plant reads one gust field, but its own motion is a pair of steady sine waves times the air of the moment. Trees therefore beat like a clock in every wind, a stem reacts to a gust at once, leaves tremble in the lightest air, and the pale wave in a meadow is a brightness factor that ignores where the sun and the eye stand.

## Decision

A plant is a damped oscillator with a natural frequency and damping. Its answer is a closed function of place and clock, with no stored state:

1. **Forced part.** Each of the field's three octaves is read once, at the oscillator's gain and phase lag for that eddy size (`osc_air`). A lag in time is a shift upwind, so it costs nothing extra.
2. **Ringing.** What the eddies hold near the natural frequency comes back as a sum of three lines inside the width of the resonance (`ring`). Its size is not chosen: it is the field's variance at that frequency times the resonance width (`ring_size`), with a -5/3 tail for eddies the field does not draw. Without the tail nothing above about 0.4 Hz would move at 5 m/s.
3. **Shape.** Stems carry their bend in the upper part, drag grows as U^1.2 because plants fold, limbs swing about their joints without stretching, and the smallest eddies pass through a crown limb by limb.
4. **Leaves** let go above a wind speed (1.2 m/s times 0.75 to 1.45 for flat stalks, 2.6 for others) and then hardly grow with it.
5. **Grass waves** come from the tilt of the blades. Near blades keep plain lighting on their bent geometry; the far canopy tilts the blade directions it already lights.

| Class | Hz | Damping | Source |
|---|---|---|---|
| Conifer stem | 4.8 / height, 0.17 to 1.1 | 0.045 + 0.003 U | [Moore and Maguire 2004](https://link.springer.com/doi/10.1007/s00468-003-0295-6): 602 trees follow diameter over height squared. Height alone is our stand-in |
| Broadleaf stem in leaf | same | 0.075 + 0.003 U | [Jackson et al. 2019](https://pubmed.ncbi.nlm.nih.gov/31164076/): 8.6% in leaf, 3.9% bare |
| Limb | 0.9 to 1.1 | 0.12 | chosen, no measurement found |
| Shrub | 1.2 | 0.12 | chosen; pine saplings measured 0.6 to 0.8 Hz (Sellier and Fourcaud 2005) |
| Grass tiller | 1.8 | 0.13 | chosen; 16 cereals average 1.37 Hz ([PMC6533727](https://pmc.ncbi.nlm.nih.gov/articles/PMC6533727), read in a search summary) |
| Leaf, flat stalk | 3 to 5 | | [PMC5234829](https://pmc.ncbi.nlm.nih.gov/articles/PMC5234829): 3 to 5 Hz at 2 to 4 m/s, onset near 1.5 m/s |
| Leaf, other | 4.5 to 6.5 | | [Tadrist et al. 2018](https://pmc.ncbi.nlm.nih.gov/articles/PMC6000177): 6 +- 1 Hz (cherry), flutter in light wind, limbs in strong wind |

The rates of the ringing use a fixed damping (0.06 and 0.09 for stems), because a rate that follows the wind makes the swing jump once the clock is large; only the size of the ringing sees the wind. The aerodynamic part of damping is chosen, not measured. Most papers were read as abstracts or search summaries.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Springs with stored state per plant | History is lost at every change of detail, and two runs differ |
| Convolution over past gusts per vertex | Exact also in phase, about 20 field samples for a tree. Worth it once a compute pass works per plant instead of per vertex |

## Consequences

The first swing after a gust is not tied to the moment the gust arrives: the ringing has the right size and width, but a hashed phase. Limbs answer a gust before the stem does, since they are stiffer; relative to the stem they follow it.

**Known and not known (2026-12-25, 01:05).** Known: the closed form matches the integrated oscillator, all shaders compile, a reviewer read the code. Not known: how it looks. The app was not built with it, so there is no clip, no blind verdict, no ghosting measurement and no timing. It stays off (`STW_PLANT_OSC=1` turns it on).

## How we would know we were wrong

`layers/plant-motion/tools/oscillator_check.py` solves the true equation. Today the closed form's rms is within 4% in 15 cases (five plants, three winds), and its forced part correlates 0.68 to 0.93 with the truth. We were wrong if that breaks, if a blind viewer prefers the older clips, or if shimmer against a supersampled reference rises.
