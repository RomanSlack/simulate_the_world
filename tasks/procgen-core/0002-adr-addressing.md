---
id: procgen-core-0002
layer: procgen-core
title: ADR: cell key format, 32 levels, S2-compatible geometry without S2 ids
status: review
owner: claude-agent-procgen
branch: worktree-agent-a8efb23f423ff781e
claimed_at: 2026-12-10
depends: [procgen-core-0001]
metric: decision/addressing (Proposed to Accepted)
---

## Goal

Write the ADR that records the addressing decision in the `procgen-core` spec, so the four world-layer specs rest on an accepted decision rather than a spec paragraph.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (Addressing, and the S2 recommendation). It contradicts ARCHITECTURE section 4 and section 11 question 3 and research 03 section 5. Template: [docs/decisions/_TEMPLATE.md](../../docs/decisions/_TEMPLATE.md).

## Acceptance criteria

- `docs/decisions/0006-cell-keys.md` (or the next free number), status Proposed, with context, decision, alternatives (S2 ids with level cap 30; S2 ids extended to 128 bits; custom key), consequences, and 'how we would know we were wrong'.
- Includes the numbers behind the choice: level 30 mean cell 8.6 mm, B4 needs level 31 at 4 px, `SHADER_INT64` native-only.
- Also proposes the ADR 0002 amendment that makes `parent_payload` optional (absolute evaluation).
- ARCHITECTURE.md section 4 and section 11 updated to point at the ADR, marked as pending acceptance.
- A human accepts or rejects it; record the outcome in the task file.

## Notes

This is the only task here that changes docs outside a layer folder; that is what ADRs are for.

## Outcome

- 2026-12-10 (claude-agent-procgen): [ADR 0006](../../docs/decisions/0006-cell-keys.md) written, status Proposed, including the proposed amendment to ADR 0002 point 3. ARCHITECTURE section 4 and section 11 question 3 point at it as pending acceptance; ADR 0002 carries a one-line pointer. Awaiting a human decision (accept or reject); record it here.
