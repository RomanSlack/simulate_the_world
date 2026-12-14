# ADR 0079 Terrain profiles at river cliffs

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, water-rivers

Pass a read-only height query from the app to the river constructor. Evaluate the published height_at contract at level 22 once at large steep breaks. Intersect falling parcels with that profile. The reach endpoints alone flatten cliffs into long uniform grades. Existing callers without terrain retain the slope model. The query samples the centreline, so it can miss lateral shelves.
