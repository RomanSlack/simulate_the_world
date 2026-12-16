# Tasks

One file per task: `tasks/<layer-id>/<NNNN>-<slug>.md`. The claiming protocol, frontmatter fields, and definition of done are in [../AGENTS.md](../../AGENTS.md#tasks-and-claiming).

Find open work:

```sh
grep -l "^status: open" tasks/*/*.md
```

Current wave (2026-12-10):

1. `tasks/spikes/`: throwaway experiments that test the assumptions most likely to break the architecture. Results go in the journal; spike code lives in `spikes/` and is never imported by engine code.
2. `0001-write-layer-spec.md` for the 8 layers Phase 1 needs. Specs for the other Dive layers are `deferred` until the skeleton exists, because specs written before any engine code would be guesses.
