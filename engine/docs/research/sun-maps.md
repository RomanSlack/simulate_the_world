# Maps drawn from the sun

Who draws what, for whom, and how often (fast-sunmaps, 2026-12-25). Sizes and formats are read from the code at f82b24f8.

| map | size, format, memory | area | casters | redrawn | read by |
|---|---|---|---|---|---|
| `trees_broadleaf.sun_depth` | 2048², D32F, 16.8 MB | 512 x 512 m across the sun, 1024 m deep, centred on the camera, 25 cm texels | `trees_broadleaf.sun` (clears), `trees_conifer.shoots_sun`, `shrubs.near_sun` (crowns within 45 to 60 m) | every frame: all casters sway | `app.surface_resolve` |
| `trees_broadleaf.far_shadow` | 2 x 2048², RG16F, 33.6 MB | rings of 1843 m (0.9 m texels) and 5530 m (2.7 m) | every own broadleaf placed within 3 km; no conifers, no wind | camera moved 40 m, sun turned 0.002 rad (27 s), new placement | `app.surface_resolve`, past the sun map |
| `terrain_micro.talus_sun` | 2048², D32F, 16.8 MB | 40 to 1200 m wide by camera height, 2 to 59 cm texels | talus blocks above 1.2 texels | every frame, though blocks do not move | `app.surface_resolve` |
| `app.joint_depth` (`app.blocks_sun`) | 2048², D32F, 16.8 MB | 56 or 500 m, fixed on the ground | study blocks | every frame | `app.surface_resolve`; only with `STW_*_BLOCKS`, and then in place of the talus map |
| `lighting.sun_cascades` | 3 x 2048², D32F, 50.3 MB | 32 m to 32 km | cluster pool | bands, slices | not created by the app (`cascades: None`), benches only |
| `light.horizon_pages` | 128 pages of 128 KB, 16 MB | 6 levels of 3 x 3 pages and up to 48 pages in view | terrain heights | a page once, when it comes into reach; does not depend on the sun | `lighting.sun` |
| `clouds.sun_transmittance` | 1024², R16F, 2 MB, plus back and work copies | 96 x 96 km, wider from high up | clouds | sliced over 64 frames (256 below 20 deg), dissolving to the next; held while nothing moves | `lighting.sun` |

Nothing reads the tree, talus or block maps outside the picture: the resolve looks them up at the visible point of each pixel.
Water mirrors and the grass and shrub passes do not bind them (`git grep SUN_DEPTH`, `TALUS_SUN`). A pass that starts to read one of them
at points outside the view (a mirror, a light shaft) must widen the test in `stw_render_core::cull::shadow_in_view`.
