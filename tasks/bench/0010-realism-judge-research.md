---
id: bench-0010
layer: bench
title: Research and prototype automated realism judges for hill-climbing
status: claimed
owner: claude-agent-judge
branch: (agent worktree)
claimed_at: 2026-12-10
depends: []
metric: judge agreement with human realism rankings (rank correlation) on a calibration set
---

## Goal

Every realism climb (S8b grass, S10 ground, atmosphere, clouds) needs a score that tracks "looks real" without being gamed. Survey and prototype judges: full-reference metrics (SSIM, LPIPS, FLIP, DISTS), no-reference and distribution metrics (FID/KID/CMMD on image sets, power spectra, histogram statistics), vision-language-model judges (pairwise "which is the photo?"), and human panels. Measure agreement and gaming risk on a calibration set, recommend the bench's realism gate composition (ADR 0005 judges stage), and deliver a reusable scoring tool under bench/.
