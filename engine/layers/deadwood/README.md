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

## Cost (indicative, shared RTX 4090, eight forest views at 1920x1080)

`deadwood.draw` p50 0.08 ms, `deadwood.sun` p50 0.07 ms. CPU `set_frame` 0.6 to 0.8 ms for 30,000 pieces (best of 8, loaded machine). No exclusive timing, RTX 4070 SUPER not measured.

## Judged

Blind critic, seven of seven for dead wood over none, two of two for the later round over the first (`experiments.jsonl` dw-06, dw-08, dw-09).

## Not yet

- a broken snag is as thin as a small tree: the map scales its stem to the broken height (`trees-conifer` map.rs), near and far alike;
- shimmer in continuous flight and snow on logs are not checked;
- driftwood along creeks (rivers are off by default), juniper skeletons (no juniper in the stand data), limber pine's own load;
- a ground tone for logs past 320 m;
- each fallen tree tied to a stem of the stand's history.
