# ADR 0067: Creative flight and terrain residency

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw and terrain

## Context
Flight 32 reproduced detached terrain during a rapid climb. Synchronous page loading still showed it in flight 33.

## Decision
Test using the finest resident data available at generation time for requested clusters. Preserve the page budget and keep movement independent of the data loader.

## Alternatives considered
Reducing climb speed would still leave the underlying mismatch.

## Consequences
Check both the climb and subsequent level travel. No change to the public terrain interface.

## How we would know we were wrong
Detached tiles or holes in the same replay require a different explanation.
