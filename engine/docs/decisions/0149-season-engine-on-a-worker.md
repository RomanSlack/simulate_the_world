# ADR 0149: Until layers swap their season data in place, build the next season's engine on a worker

**Status:** Proposed. It would replace one rejected alternative of ADR 0043 (Accepted), so nothing here ships before a human accepts it.
**Date:** 2026-12-25
**Affects:** apps/stw, render-core (`GpuContext` becomes `Clone`)

## Context

ADR 0043 decided that each layer loads and applies its season data in place. Those tasks (terrain-0037, water-lakes-0012, snow-ice-0006, trees-conifer-0035) are deferred, and the main-thread build has grown from 2.2 s to between 3.2 and 4.6 s since. On 2026-12-24 the lead asked for the build on a thread.

ADR 0043 rejected that: `Engine` holds `Rc` state, an `unsafe impl Send` wrapper is an invariant any layer could silently break, and the failure is a data race. That argument still holds.

## Decision

1. `apps/stw` builds the next season's engine on a worker, draws 40 frames with it offscreen, and swaps it in at the start of a frame. Playback waits for the worker, so it stays deterministic.
2. The worker has its own rayon pool. In the shared pool the frame's parallel loops waited up to 200 ms behind the tree crown library.
3. The wrapper `NewSeason` is `unsafe impl Send`. It is sound only while no layer keeps an `Rc` in a thread local or hands one to the caller. No check enforces that.
4. ADR 0043 stays the goal. When its four tasks are done, this is removed.

## Evidence

L40S, shared, owner pose, walking, June to July 2012, longest frame: 3,900 ms before; 217 to 267 ms on a worker in the shared pool; 67 and 83 ms with its own pool. The swap takes 0.3 to 0.5 ms. Images across the change equal two runs of one build (mean 0.325 and 0.326 of 255). Not measured on the RTX 4070 SUPER, nor the memory of two engines alive at once.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| ADR 0043 as decided | Better: no second engine and no unsafe code. Four layers must change first |
| `Rc` to `Arc` in all layers | Makes the compiler check point 3; touches about 12 layers |
| Keep the freeze | 3 to 5 s at every month step |

## How we would know we were wrong

- A data race or a crash after a season step, or a layer that gains a thread-local `Rc`.
- Two engines do not fit into the 12 GB of the RTX 4070 SUPER.
