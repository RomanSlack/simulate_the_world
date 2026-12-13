# ADR 0054. Local airborne snow from storm forcing

**Status** Proposed
**Date** 2026-12-13
**Affects** weather, apps/stw, snow-ice

## Context

Deposited mass and visible snowfall need a common weather source. A
millimetre of liquid equivalent gives no unique visibility without a
model of particle form and fall velocity. See the
[reference study](../research/airborne-snow.md). Changing the camera
must not move the snow at a fixed world position.

## Decision

Use a per-frame Weather value with solid precipitation in mm liquid
equivalent per hour, near-surface air temperature in Celsius, wind
velocity toward east and north in m/s, and world seconds (ADR 0039).
The mass solver owns the precipitation phase partition. A local
renderer samples this forcing without returning particles as deposits.
STW_SNOWFALL allows a controlled standalone comparison. An integrated
STW_SNOW_EVENT can supply a time-varying rate and weather. Habit
selection is continuous in temperature unless overridden.

Draw resolved flakes after stationary TAA and before camera optics.
The veil and particles use the existing reversed depth and HDR
attachments. Sample hashed ECEF volumes, evolving positions analytically
from world time. Hard-limit instances and represent distant snow as
optical extinction.

## Alternatives considered

A depthless screen effect follows the lens and crosses nearby surfaces.
A stateful world particle simulation needs checkpoints and a new
handover contract to scrub time. Deposit mass should not depend on how
many particles the GPU can afford.

## Consequences

No storm history is required by the renderer. A discontinuous change
in supplied wind can still jump the pattern. Smooth velocity changes
upstream or supply a cumulative displacement before simulating fronts.
The current prototype is ground-local. Attenuation follows opaque depth
and does not resolve a water surface, buildings or canopy interception.

## How we would know we were wrong

Reject the approximation if a walking or returning camera reveals a
shell, stopping and resuming time changes the seed, or light snow erases
near contrast. Recover a dedicated cost slice before enabling by default.
