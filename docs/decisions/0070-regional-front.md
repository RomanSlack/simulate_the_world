# ADR 0070. A regional front in a global weather field

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** clouds, apps/stw

## Context

ADR 0058 prescribes three layers around the Wasatch. Filling every node with them lets the east-facing half-plane reach the antimeridian. The result changes the sky over distant continents and leaves a seam at the longitude wrap.

## Decision

For the explicit wasatch-east scene, load the default June 2012 ERA5 background on an exact calibration cache hit. Inject the local sounding after calibration. Use a smooth distance weight on the 0.25 degree nodes, full through 80 km and zero at 280 km from the event centre. Interpolate cover and area-mean water and ice paths. Keep the existing front motion within the local area. Carry the node weight in the unused fourth channel of the last cloud texture slice. Use it for both cloud and shadow rays, local coverage modulation and the approximate CPU sunlight column. The same field applies at every altitude.

## Alternatives considered

A camera altitude switch would replace weather during ascent. Two simultaneous volume marches would add a second sky calculation and duplicate atmospheric transport. The regular weather inputs already provide global coverage and layer winds.

## Consequences

The result is a controlled scenario with a dated background. The June analysis does not describe the local winter event. Blended columns in the transition are uncalibrated. If the file or matching cache is missing, warn and restrict the event to its region over otherwise clear sky. The interactive launch path must never solve a global calibration on a miss.

## How we would know we were wrong

Reject if the core sounding changes, distant nodes differ from the calibrated input, a date-line cutoff appears, the weather controls clear unrelated continents or an ascent reveals a layer switch. Measure cold startup and the wider marching shell on the pod.
