---
id: bench-0011
layer: bench
title: Research the theory and practice of appearance prefiltering for vegetation and other masses
status: claimed
owner: claude-agent-prefilter
branch: (agent worktree)
claimed_at: 2026-12-10
depends: []
metric: a shared framework (docs/research/07) that S12, S13, S10 and ecology adopt
---

## Goal

Forests, meadows, gravel, scree, snow, clouds: all are masses that are aggregates far away and individual objects up close. Write docs/research/07-appearance-prefiltering.md surveying and comparing the methods (aggregate BRDFs and microflake/SGGX volumes, hybrid mesh-volume LoDs (Loubet and Neyret 2017), LEAN/LEADR, octahedral impostors, Nanite-style cluster LOD including recent foliage approaches, Horizon/Ghost of Tsushima/MSFS vegetation pipelines, statistical shadowing and gap-fraction models from remote sensing such as GORT and PROSAIL/SAIL canopy models), state the engine-wide contract (what each level must preserve: mean radiance, angular dependence, shadowing, temporal behaviour under wind), and propose an ADR draft for it.
