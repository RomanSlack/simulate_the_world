# ADR 0078 Waterfall spray and wind

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw and water-rivers

Use the same ECEF air velocity as vegetation in RiverFrameInput. Large drops move ballistically. Fine mist relaxes toward the local wind over a fraction of a second. Estimate the recent wind as constant over a packet lifetime. This keeps work bounded and permits direct evaluation after seeking. Fast wind changes can still move existing packets. A separate random drift would diverge from nearby plants.
