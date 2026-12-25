# Layer: Dead wood (`deadwood`)

**Maturity:** M1 (first live version, on with `--trees`, off with `STW_DEADWOOD=0`; ADR 0142, proposed)
**Depends on:** `trees-broadleaf` (surface, depth, sun map, standing trees), `trees-conifer` (dead conifers of the stand map), `planet-shape`, `procgen-core`, `render-core`

Snags, fallen trunks in five decay classes, stumps, root plates and their pits, branches over 25 mm. The forest floor (needles, cones, twigs under 25 mm) belongs to `ground-litter`.

## How it works

| File | What |
|---|---|
| `src/loads.rs` | dead wood of seven forest types from FIA plots, and the fallen trees that give it back |
| `src/place.rs` | fallen trees by integer hashing: decay class, open spot, fall direction, pieces, plate, pit, stump; broadleaf snags; branches |
| `src/mesh.rs` | 13 shapes x 4 variants x 3 levels, all generated |
| `src/pass.rs` | CPU culling and level of detail, `deadwood.sun`, `deadwood.draw`; a new window is placed in the background every 18 m |
| `shaders/deadwood.slang` | checks, fibres, bark patches, cubical rot, aspen scars, lichen, moss, snow cap |
| `examples/look.rs` | bench view of the dead wood alone on a bare slope (not the engine): `tools/look.sh NAME [views]` |
| `tools/set.sh` | engine views with and without, many poses in one start |

A fallen tree stands for a real event: a storm throws neighbours the same way, steep ground pulls them downhill, the trunk lies in the most open of three spots and never through a living stem.

## Measured against

Generated against inventory, per hectare at mean cover (`cargo test -p stw-deadwood -- --nocapture`): see `experiments.jsonl` for the latest table. The limit is 15% on pieces, metres and cubic metres for every type.

## Assumed, not measured

- shares thrown / snapped / rotted off, plate size, mean piece length per decay class;
- `SILVER` (sun-bleached wood), `ROT`, `DUFF`: by eye. `GREY`, `FRESH`, `TWIG`, `MOSSY` and the barks come from `docs/research/measured-optics.md` (swarm lane `optics`).

## Cost (indicative, shared RTX 4090, 1920x1080)

| view | `deadwood.draw`, median |
|---|---|
| gap, a snag 2 m from the camera | 0.61 ms (0.97 before frayed pieces had their own pipeline) |
| clearing, forest edge | 0.18, 0.08 ms |

`deadwood.sun` and `deadwood.sun_near` 0.05 to 0.09 ms each. CPU `set_frame` 0.6 to 0.8 ms for 30,000 pieces (best of 8, loaded machine). Near bark is the costly part: about ten surface lookups per pixel. No exclusive timing, RTX 4070 SUPER not measured. A dense aspen grove could not be timed: other jobs slowed every pass there.

## Judged

Blind critic, one judge per pair: dead wood over none in every pair so far (spruce-fir, clearing, forest edge, root end, aspen); each later round over the one before (`experiments.jsonl` dw-06 to dw-13).

## Not yet

- a broken snag is as thin as a small tree: the map scales its stem to the broken height (`trees-conifer` map.rs), near and far alike;
- shimmer in continuous flight is not measured (12 stills in a row and January snow looked right);
- branches on the ground are smooth tubes up close; root ends are straight sticks without a swirl into the trunk;
- wood ignores water, rock and boulders: stumps, plates and upright snags can stand in a creek, logs can pass through blocks, and a wall near trees can carry a stretched log (found by second-wood; no fix yet);
- gathering the stems every 36 m costs 6 to 16 ms on the render thread (second-wood's CPU copy, loaded pod);
- driftwood along creeks (rivers are off by default), juniper skeletons (no juniper in the stand data), limber pine's own load;
- a ground tone for logs past 320 m;
- each fallen tree tied to a stem of the stand's history.
