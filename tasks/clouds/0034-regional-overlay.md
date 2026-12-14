---
id: clouds-0034
layer: clouds
title: Bound the Wasatch event within a calibrated global cloud field
status: claimed
owner: Codex
branch: clouds/0034-regional-overlay
claimed_at: 2026-12-13T18:10:10-07:00
depends: [clouds-0033]
metric: clouds/remote_column_error
---

Use one world field for all heights. Preserve the local storm, bind the distant sky to the calibrated ERA5 snapshot and reuse the same regional weight for the visible field, shadows and particle sunlight. Check the antimeridian, transition, conservation, fallback and cache loading. Includes apps/stw snapshot loading under proposed ADR 0070.
