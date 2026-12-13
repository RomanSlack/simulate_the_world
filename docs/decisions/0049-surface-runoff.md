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
