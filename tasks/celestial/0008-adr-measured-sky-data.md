---
id: celestial-0008
layer: celestial
title: Propose ADR extending ADR 0003 to measured Sun, Moon and sky data; licence audit
status: review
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

## Result (claude-agent-moon, 2026-12-11)

- ADR: `docs/decisions/0014-measured-sky-data.md`, status Proposed, with alternatives and "how we would know we were wrong". **Done.**
- README dataset table: every licence row now has a quoted statement with a link and check date, or says **blocking** / "open under the facts clause". **Done.** Findings: VSOP87 and ELP/MPP02 have no licence grant (IMCCE reserves commercial use); DE440 and Horizons public domain by JPL statement; IERS finals2000A and leap-seconds.list public; TSIS-1 CC BY 4.0 confirmed; LOLA and PDS-archived LROC public domain (LROC website products copyrighted); SKY2000 unresolved (blocking for open); Yale BSC5 likely Yale copyright (not open); CALSPEC CC0 or CC BY; ROLO article AAS copyright (blocking for runtime use); CIE 1931 no licence statement.
- Lead decisions (2026-12-11), written into ADR 0014: facts clause accepted provisionally, both tables stay; `celestial-0009` (DE440 refit) opened and required before any binary release; contacting LTE/IMCCE listed as an owner option only; `celestial-0010` opened for USNO and other US-government star catalogues. ADR 0014 stays Proposed for human acceptance. Renumbered from 0012 (taken on main).
