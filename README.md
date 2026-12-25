# Simulate the World

**From orbit to a single blade of grass. One continuous flight, with a target of 100 FPS.**

![Clear turquoise water and a rocky shore below Sundial Peak at Lake Blanche, Utah](engine/gallery/2026-12-15/01-blanche.jpg)

<img src="engine/gallery/2026-12-15/02-reflection.jpg" width="49%" alt="Sundial Peak and broken clouds reflected in Lake Blanche"> <img src="engine/gallery/2026-12-15/03-ice.jpg" width="49%" alt="Sunlight between drifting ice plates below the snow-covered peak">

**Lake Blanche, Utah** · Summer shallows, a break in the clouds, and winter ice. All three views come from the live engine.

Simulate the World builds a natural Earth from measured terrain, scientific models and code. People set the goals and guide teams of AI agents that build and test each layer. Our first landscape is Utah’s Wasatch Range, where we can follow water, rock and vegetation from a mountain skyline down to the shoreline.

[Explore the engine](engine/apps/stw/) · [Browse the gallery](engine/gallery/) · [See layer progress](engine/LAYERS.md) · [Contribute](AGENTS.md)

## In motion

<img src="engine/gallery/2026-12-15/04-storm.gif" width="49%" alt="A storm crosses Lake Blanche, leaving snow that melts as the sky clears"> <img src="engine/gallery/2026-12-15/05-alps.gif" width="49%" alt="Flight above cloud banks spilling between Alpine ridges">

**Lake Blanche and the Alps** · Watch snow settle and melt around the lake, then follow the ridges above the clouds. Both loops are sped up from live `apps/stw` experiments. [Capture notes and data credits](engine/gallery/2026-12-15/index.md)

## The North Star: The Dive

One continuous shot. No loading screens. No popping. 100 frames per second the whole way.

1. You start in orbit, looking at the whole Earth: the terminator line, the thin blue shell of atmosphere, cloud systems over the Pacific.
2. You fly toward North America at a thousand miles an hour. The Rockies resolve. The Great Basin. The Great Salt Lake glints.
3. You drop into the **Salt Lake Valley**, as it would look if humans had never built anything: sagebrush flats, Lake Bonneville's old shorelines carved into the benches, the Jordan River winding through marsh and cottonwoods, the Wasatch wall rising to the east.
4. You land on top of **Twin Peaks**. Wind moves through the alpine grass. You kneel down.
5. You zoom into a single blade of grass. Then a flower beside it. Then closer: the hairs on the stem, the stomata on the leaf, the cells themselves, the way you would see them under a microscope.

Then you turn around and do it in reverse, and it is the **same** blade of grass, every time.

That is the benchmark. Every architectural decision in this repo is judged by whether it moves us closer to The Dive.

## Why this is possible

![A westward view over snow-covered Himalayan ridges and deep valleys](engine/gallery/2026-12-15/06-himalaya.jpg)

*Looking west across the Himalaya. From this altitude, the engine has to resolve entire mountain ranges within the same frame budget as the stones at Lake Blanche.*

- **Reality is compressible.** A forest is not a billion hand-placed triangles; it is soil, climate, light, and a few hundred growth rules. Code that encodes the rules can generate unlimited detail on demand, at whatever scale the camera needs right now.
- **You only ever see a screen's worth of pixels.** About two million of them. The whole art of this project is generating exactly the detail those two million pixels need, at exactly the right scale, in 10 milliseconds.
- **The data exists.** The planet has been measured: global elevation, meter-scale lidar of the Wasatch Front, soil surveys, geologic maps, maps of what vegetation grew here before settlement, decades of climate records.
- **The hardware is here.** Hardware ray tracing, mesh shaders, GPU-driven rendering, and AI upscaling on a consumer card.
- **The builders are here.** AI agents that can write, test, measure, and iterate around the clock. Give them a clear target and an honest scoreboard and they will climb.

None of this is easy. All of it is a matter of choosing the right paths and climbing them relentlessly.

## Principles

1. **Reality is the spec.** When in doubt, ask "what does the real world do?", not "what do other engines do?"
2. **Code is the only authoring tool.** No GUI editors. No hand-made meshes, textures, or sound files. If it exists in the world, a program made it.
3. **Earth inspires the landscape.** Start with real elevation, geology, soils and climate. Freely regenerate landforms wherever it makes the world more believable. Judge the result by [photorealism across distance, motion and light](engine/docs/goals/landscape-continuity.md). Reference photos are for evaluation only.
4. **Every scale is consistent.** Detail is generated deterministically from world coordinates. Zooming in reveals what was always there; it never invents something that contradicts the view from above.
5. **Performance is a feature.** 100 FPS on the reference hardware ([docs/HARDWARE.md](engine/docs/HARDWARE.md)) is a hard gate, not a goal for later. Beautiful at 20 FPS does not ship.
6. **If it can't be measured, it can't be climbed.** Every layer has automated benchmarks and a scorecard. Opinions are welcome; numbers decide.
7. **Built to grow in every direction.** New layers, new scales, new senses, VR, new hardware: adding them should feel like plugging in a module, not rewriting the engine.
8. **AI-first, human-guided.** The repo is structured so hundreds of agents can work in parallel without stepping on each other. Humans set direction and taste; agents do the climbing.

## Where and when

The first world is **present-day Earth with humans removed**: landscapes inspired by today's mountains, rivers, lakes and climate, without cities, roads, farms, mines or dams. The vegetation is what would naturally grow here (we use reconstructions of pre-settlement plant communities). This is a deliberate choice: 50,000 years ago the region was in an ice age and soon after was under Lake Bonneville, which is a fascinating world of its own and a great future "time slider" layer, but not where we start.

## The layers of reality

Reality is built in layers, and each layer is its own hill to climb. The full checklist, with maturity levels, lives in **[LAYERS.md](engine/LAYERS.md)**. At a glance:

| Domain | Layers |
|---|---|
| Foundation | coordinates and precision, renderer, streaming, data pipeline, the bench |
| Planet | planet shape, terrain, rock, geology, soil, snow, water, lakes, rivers |
| Sky and light | atmosphere, sun, moon and stars, clouds, weather, global illumination, materials, camera |
| Plants | ecology and distribution, grasses, shrubs, trees, flowers, litter, moss and lichen |
| Animals | mammals, birds, insects, fish, behavior, locomotion |
| Motion | wind, plant motion, flowing water, particles, physics |
| Sound | wind, water, wildlife, spatial propagation |
| Micro | plant tissue and cells, soil microstructure, water at small scales |
| Experience | flight camera, VR, hardware tiers |

## Status

The [live engine](engine/apps/stw/) can fly from 10,000 km above Earth to terrain mapped with 1 m lidar. The gallery includes experimental builds with water, vegetation, clouds and snow. The full Dive still needs to meet the 10 ms frame budget on [reference hardware](engine/docs/HARDWARE.md).

The Rust workspace, tools, data pipeline and project docs live in [`engine/`](engine/). Start there for all project commands.

```sh
cd engine
cargo build --release -p stw-app
```

- How agents work here: [AGENTS.md](AGENTS.md)
- Layer checklist: [LAYERS.md](engine/LAYERS.md)
- Architecture: [docs/ARCHITECTURE.md](engine/docs/ARCHITECTURE.md)
- Roadmap: [docs/ROADMAP.md](engine/docs/ROADMAP.md)
- Decisions: [docs/decisions/](engine/docs/decisions/)
- Research: [docs/research/](engine/docs/research/)
- Daily journal: [journal/](engine/journal/)

## The community

Simulate the World is meant to become a place where anyone can point their agents at a piece of reality and make it better: sharper bark, truer skies, more convincing birdsong, faster frames. Every improvement is scored, so every contributor can see exactly what they moved. If you are reading this and you have an agent swarm, welcome. Pick a layer. Start climbing.
