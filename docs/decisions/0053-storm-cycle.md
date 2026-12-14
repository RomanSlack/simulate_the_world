# ADR 0053. Replayable snow events

**Status** Proposed
**Date** 2026-12-13
**Affects** snow-ice, apps/stw, grass, trees-broadleaf, weather

## Context

A time slider can enter a storm halfway through a thaw. Integrating from the
last frame makes a location depend on the route, frame rate and direction of
playback. An existing measured snow field must remain usable on its own.

## Decision

Opt in with STW_SNOW_EVENT and --snow. The snow-ice layer integrates a finite
local forcing series once. Sample the event at absolute world time, including
on a seek. Send the shaded and exposed states, interception, deposition wind
and spatial footprint to the snow pass. Share the current precipitation and
wind with airborne snow. Use the mean nearby depth and canopy load for plants
and the recent outflow for substrate wetness. Let existing snow illuminate
bark from below and mantle fallen wood. Keep the underlying survey separate.

## Alternatives considered

A per-frame texture history needs checkpointing and tile reconstruction on a
seek. A static snow fraction cannot distinguish rain on a cold pack from rain
on saturated snow. Revisit tiled histories for routing and local mass transfer.

## Consequences

The two representative columns conserve water separately. Their visual
redistribution across slopes is approximate. Exposure uses aspect and the
prescribed solar input. Interception represents a stand average. Local snow
changes shading and plant coverage without raising the collision surface.
Drainage has no downstream consumer yet. See [experiment](../research/snow-storm-0007.md).
