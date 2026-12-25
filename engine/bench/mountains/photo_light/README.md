# photo_light: is a photo-engine difference light or material?

Evaluation only (hour-1600, 2026-12-25). Results: `docs/research/light/hour-1600.md`. Scripts are kept as they ran; paths are those of that night.
Order: `targets.py` writes the `valley-bench` job (haze and light per distance), `pack.py` packs photo and render at quarter size,
`light.py` casts sun, shadow and sky factor on the 5 m lidar, `split.py VIEW dorf|srgb eng [noshade]` removes haze and prints cells and shares
(material: rock or plants by haze-free green over red, each image by its own Otsu threshold; light: four bins of sun on the slope),
`boot.py` block bootstrap, `at_1600.py` the 16:00 table and vv009 at other haze. `lrt_*.py` need libRadtran.
Use `dorf`: the engine draws with that camera curve; plain sRGB decoding puts photo shadows below the light of the air in front of them.
