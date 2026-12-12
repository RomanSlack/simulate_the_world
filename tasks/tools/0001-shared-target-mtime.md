---
id: tools-0001
layer: tools
title: tools/remote builds can pick up another worktree's artifacts when target dirs are shared
status: open
owner:
branch:
claimed_at:
depends: []
metric: correctness (binary built from the synced sources)
---

## Goal

Path crates get the same artifact file names in every worktree: cargo's metadata hash uses the path relative to the workspace root. When two worktrees build into one `CARGO_TARGET_DIR` on the pod, cargo checks freshness by mtime. rsync keeps the local mtimes, so a source edited before the other worktree's last build counts as already built, and the binary contains the other worktree's code. Seen 2026-12-12 (grass-0003): a "main" binary had the grass branch's crates in it. A second build failed with a type error from a stale `stw-water-rivers`.

## Options

1. `tools/remote` uses a per-worktree target dir (today's default, `/workspace/target/$NAME`) and refuses or warns when `CARGO_TARGET_DIR` is overridden to a dir another worktree built last. This needs a stamp file with the last worktree name.
2. When sharing is wanted for disk: before building, `touch` every file that differs from what the stamped worktree last built. This can be cheap with `rsync --itemize-changes` output.
3. Build with `-Z checksum-freshness` (nightly cargo: content hashes instead of mtimes) if the toolchain allows it.

## Acceptance criteria

- Building worktree A, then B, then A into one target dir gives A's binary bit for bit (or the script refuses).
- One line in AGENTS.md's pod section (done with this task's filing).
