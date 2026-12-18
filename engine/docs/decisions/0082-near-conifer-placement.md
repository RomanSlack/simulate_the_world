# ADR 0082. Keep nearby conifer placement stable across seasons

**Status** Proposed, 2026-12-17

## Context

The [handoff](../HANDOFF-2026-12-12.md) records 7,900 trees in July and
165,000 in September at Cecret. The July index has 32 community records.
The fall index has none. Using the current terrain for both reflectance
and existence changes the placement model as well as the colour.

## Decision

For the near conifers in [ADR 0026](0026-extra-trees-in-the-broadleaf-pass.md),
use the installed albedo set nearest day 173 for both the cover table and
the samples at tree bases. Reuse active pages if possible. The existing
explicit albedo override still takes precedence. Reject zero land share
when inferring cover from a pixel. Keep the seasonal terrain and distant
stand shading on the active date. Use the existing applied crown table
during the handover. The Dive without near trees loads no extra pages.

## Consequences and checks

Non-June scenes with nearby trees can require another pyramid (about
130 MiB on disk here). Check reload latency and memory. With fixed inputs,
compare sorted crown cell keys at Cecret and Olympus across June, July and
fall. Inspect the transition to analytic crowns and measure the walk.
The stand outside the handover still estimates cover from seasonal pixels.
Its stability remains open. The calibration unit test alone cannot
establish scene parity.
