# ADR 0049. Local surface runoff and receiving water

**Status** Proposed
**Date** 2026-12-12
**Affects** apps/stw, water-lakes, water-rivers, materials

## Context

The river network starts at catchment scale. Water on soil and rock
below this threshold has no route to it. The regional river bake lists
14 mouths and all terminate in body 1. The local Blanche product also
uses id 1, for a different body. Id alone cannot identify a receiver.

## Decision

Use a fixed geographic event and sample terrain through height_at. A
bounded conservative grid in apps/stw receives prescribed precipitation
and a spring, routes water under gravity, retains depressions, removes
infiltration and accounts for flow into mapped channels, lakes and open
edges separately. Use the local Region and the river channel query at
each cell. Feed a surface film to material resolve and a local inlet to
water-lakes. Preserve standing levels and baked river discharge for now.
Use the same world clock for propagation and shading.

This is an opt-in coupling experiment. The grid represents terrain,
excluding explicit loose blocks, and the sink response is one-way. No
change to existing data products or the Dive preset.

## Alternatives considered

Screen-space trails lose mass and change paths with the camera. A global
fine grid would spend time outside active storms. Streaming cells across
tile boundaries needs a shared flux and checkpoint contract before the
event can grow beyond a single domain.

## Experimental interfaces

Register the channel before the lake, leaving the monthly lake coverage
in control of flooded terrain. STW_INLETS=1 tests the entrance search
with both layers active. Supply up to four nearby mapped inflows and
one local pulse, expressed in ECEF metres, body id, cubic metres per
second, downstream east/north and width in metres. A zero width denotes
a transient surface source. Filter in channel widths and fade before a
source leaves the set. This changes no baked reach, level or body id.

Publish rain_impacts.slang from water-lakes to the app for the common
rain footprint. Inputs are local east/north metres, event seconds,
pixel footprint and normalized rain intensity. Output is a slope
perturbation. The localized forcing is synthetic. A weather driver,
a discharge feedback contract and network propagation remain open.

With STW_LAKES_SCENE enabled, Lakes::prepare registers waves and the
pre-water color capture. Lakes::dry_scene supplies the optional,
pre-exposed HDR texture to the river pass. Lakes::register_surface
follows the channel. Existing standalone clients can still use
Lakes::new. Wide, calm reaches iterate the reflected ray against
visible scene depth, rejecting hits below water, inconsistent depths
and rays outside the frame. Reuse the sky integral on failure.

## Proposed amendment, 2026-12-13, water-rivers-0013

Carry an integer mass budget for mobilizable, suspended, redeposited
and exported mineral fines alongside the local water budget. The optional
STW_FINES_G_M2 sets the initial erodible mass per square metre (0 to
1000). Otherwise use an uncalibrated slope and rock-exposure proxy.
Material resolve reads a second plane of the local film map, with
suspended mass per area and net deposit. Keep Fresnel reflection outside
the sediment transmission term.

An event can report a flow-weighted centroid for each receiver class.
The channel frame takes ECEF position, litres/s and grams/s. The
zero-width lake inflow takes concentration in g/L with its discharge in
m³/s. A mapped lake mouth keeps its existing width and direction.
Receiver optics approximate immediate dilution, with no feedback to the
baked hydrograph or claim of downstream sediment storage. A single
centroid can misplace separate tributaries. Use receiver-specific queues
before extending to a catchment.

For the channel clast experiment STW_FREE_SURFACE=1 adds a local
visibility buffer over the STW_RIVER_BLOCKS coordinate. Keep this opt-in
pending independent motion and budget checks. Other layers still see the
opaque depth. No change to the global depth contract.
