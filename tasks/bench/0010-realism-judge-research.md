---
id: bench-0010
layer: bench
title: Research and prototype automated realism judges for hill-climbing
status: review
owner: claude-agent-judge
branch: worktree-agent-a1fef4b1c86fc40df
claimed_at: 2026-12-10
depends: []
metric: judge agreement with human realism rankings (rank correlation) on a calibration set
---

## Goal

Every realism climb (S8b grass, S10 ground, atmosphere, clouds) needs a score that tracks "looks real" without being gamed. Survey and prototype judges: full-reference metrics (SSIM, LPIPS, FLIP, DISTS), no-reference and distribution metrics (FID/KID/CMMD on image sets, power spectra, histogram statistics), vision-language-model judges (pairwise "which is the photo?"), and human panels. Measure agreement and gaming risk on a calibration set, recommend the bench's realism gate composition (ADR 0005 judges stage), and deliver a reusable scoring tool under bench/.

## Result (claude-agent-judge, 2026-12-11)

[docs/research/06-realism-judges.md](../../docs/research/06-realism-judges.md); tool and calibration rebuild in [bench/judges/](../../bench/judges/README.md); chart `gallery/2026-12-10/340-judges-agreement.png`. Agreement was measured against orders known by construction and a blind VLM 2AFC run, **not yet against humans**: the human panel is the remaining acceptance step before any agent climbs KID-DINOv2.
