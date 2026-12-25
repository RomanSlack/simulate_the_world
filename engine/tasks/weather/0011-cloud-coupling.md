---
id: weather-0011
layer: weather
title: Convert half floats without the clouds layer, and gate rain on the whole column
status: open
owner:
branch:
claimed_at:
depends: []
metric: rule 6 list of tools/gates.py
---
Two small faults in how `src/air.rs` uses `clouds`. Neither was run, both come from reading the code at 6d5471657.

**1. Number conversion.** `set_frame` calls `stw_clouds::field::f16_bits` to pack the ground map. That is a general f32 to f16 conversion, not a cloud output, so the clouds README does not list it. Fix: add the `half` crate, which `wetland` already uses, and write `half::f16::from_f32(x).to_bits()`. Both round to nearest even. (`lighting-gi` and `ocean` carry copies of the same function; not part of this task.)

**2. Rain gate.** `cloud_tau_near` returns the largest optical depth of a single layer. `set_frame` turns rain off when that is below the threshold. But `air_map.slang` and `rain_mm_h` add the low and the middle layer before they compare with the same threshold. Example for `--weather storm` (threshold 45): layers of 30 and 30 give rain at the eye and wet ground, but no shaft in the air. Fix: add the two layers of each column, then take the largest column.

**Acceptance**
- `tools/gates.py` no longer lists `f16_bits` for `weather`; a test compares both conversions over all finite f16 values and the midpoints between them.
- A CPU test with layers of 30 and 30 and a threshold of 45 fails before and passes after: the gate is open wherever `rain_mm_h` is above 0 for a uniform deck.
- `layers/weather/tools/set.sh` before and after: no rain shafts on days without a storm (threshold 240).
