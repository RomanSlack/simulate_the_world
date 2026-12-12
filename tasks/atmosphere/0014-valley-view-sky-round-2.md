---
id: atmosphere-0014
layer: atmosphere
title: "Valley View sky round 2: hue, brightness and the measured aerosol phase function"
status: claimed
owner: claude-agent-sky8
branch: atmosphere/0014-valley-view-sky-2
claimed_at: 2026-12-11
depends: [atmosphere-0013]
metric: sky dE2000 p95 vs libRadtran clean sky (3.40 after 0013); sky dE vs clean-day photos (10.6); L* offset vs photos (about -7)
---

## Goal

Continue the sky climb from atmosphere-0013 (see its task file and the README log) at the owner's Valley View camera (docs/goals/valley-view.md): clean natural air, no pollution.

Open items from 0013, in the order to try:
1. Sky hue 5 to 9 deg more violet than libRadtran (three-wavelength rendering). Find the physically right fix (more spectral samples or a proper spectral-to-RGB integration) rather than a fitted 3x3 matrix; ADR if the colour contract changes.
2. Renders about 7 L* darker than clean-day photos: camera colour processing beyond the tone curve (camera-optics: white balance, colour matrix, phone-style processing).
3. ONAQ's measured aerosol phase function (1.2 to 1.4x more scattering at 60 to 180 deg than the current model).
4. A larger clean-day photo set near heading 156 (0013 had 5). Wikimedia asks automated clients for a User-Agent with contact details: use a generic project client name and no personal email; if blocked, fetch slowly via the category API thumbnails that worked for bench/judges/fetch_refs.py.

## Acceptance

Each item measured before/after (metrics above), logged in experiments.jsonl, gallery before/after at the owner's camera; Dive default unchanged unless an ADR says otherwise.
