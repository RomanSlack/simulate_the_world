# ADR 0055. Cloud radiance for water

**Status** Proposed
**Date** 2026-12-13
**Affects** clouds, water-lakes, water-rivers, ocean shared shader, apps/stw

## Context

The sky integral used for lake reflection sampled clear air even underneath
overcast. The same discrepancy affected river and lake ice shading. A
single irradiance multiplier cannot place a blue opening next to a gray deck.

## Decision

Use the existing sky pass readback. Keep 16 by 16 pairs of cloud radiance
and transmission in a fixed local east and north frame. The clear term
continues to use the atmosphere shader. Expose this directional grid beside
the existing sky irradiance ratio for the lake and river frame inputs.
Advect nothing with camera rotation. Reindex the rotating sky quadrature
from the actual GPU azimuth and smooth over 0.55 seconds.

For directions visible in the scene, let the lake read clouds.radiance
after reconstruction and before the main sky composite. The atmosphere
and celestial passes still composite over water. Use the projected ray
only on sky pixels, with a boundary fade to the directional estimate.
Keep terrain reflection and existing refraction paths. Reset the grid
with sky history. STW_CLEAR_WATER_SKY=1 disables both corrections for
paired checks. Screen detail requires STW_LAKES_SCENE=1.

## Alternatives considered

An extra reflected cloud march would repeat the most expensive part of
the view. A screen-only lookup loses all information looking down. A
directional-only grid blurs small openings, demonstrated in water-sky-01.

## Consequences

Adds 4112 bytes per water frame uniform and no additional ray marches.
One cloud direction represents each unresolved wave lobe. History
arrival is asynchronous like the existing sky ratio. The broader field
can lag rapid weather changes. Screen matching assumes distant clouds.
The river and ice use the coarse field for the sky, without the additional
lake screen sample. The open ocean pass has not been integrated.
