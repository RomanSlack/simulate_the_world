---
id: celestial-0008
layer: celestial
title: Propose ADR extending ADR 0003 to measured Sun, Moon and sky data; licence audit
status: claimed
owner: claude-agent-moon
branch: celestial/0003-0008-moon
claimed_at: 2026-12-11
depends: [celestial-0001]
metric: maturity/celestial (unblocks M2 data inputs)
---

## Goal

ADR 0003 allows "measured observations of Earth". Star catalogues, the solar spectrum and Moon maps are measured data about other bodies. Write a Proposed ADR (copy `docs/decisions/_TEMPLATE.md`) that extends the allowed list, and audit each celestial dataset's licence for the `open` profile.

## Context

Spec open questions 1 and 2. The line to draw: a Moon map is allowed only as a calibrated physical quantity (normal albedo at a stated wavelength, elevation in metres), never a photograph used as a texture. Gaia DR3 may be CC BY-SA, which ADR 0003 restricts to `research`.

## Acceptance criteria

- ADR file with status Proposed, alternatives considered, and "how we would know we were wrong".
- README dataset table updated: every UNVERIFIED licence either confirmed with a link or marked as blocking.
- A human accepts or rejects; tasks 0005 and 0006 record the outcome.
