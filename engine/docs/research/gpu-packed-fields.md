# Packed vec4 fields: which component means what

Generated 2026-12-25 from swarm tip 217f56070 (test-layout). Offsets, order, names and types of every
struct are checked by `layers/procgen-core/tests/gpu_layout.rs`; **no test knows what a component means**,
so this table is for people. It goes stale: before you take a component, read the field in the shader.

- "meaning" is the comment at the field in the Slang struct, "written" the Rust expression, "read" the
  number of places per component. **free** = no shader reads it by name today, so it is the place to look for a slot.
  "unread here" = the same, but another file or struct of the folder reads a field of that name: check before use.
  A free component can still be written (a constant 0 or 1), or be claimed by a branch that is not merged.
- Not in the table: plain storage buffers indexed by hand (`forms` in stand.slang and shrubs.slang, `cl_tables`,
  `cl_params`, `drift_offs`), vertex attributes, bench and probe shaders.
- Readers are found by variable name; a struct passed on under another type is missed. Up to 3 writers are shown.
  A struct with two shader files (broadleaf and leaves share one buffer) is listed twice: a component free in one
  can be in use in the other.

## Taking a component

1. Look for **free** here, then `git grep 'field\.[xyzw]*w'` in the shader and in the pending branches.
2. Write its meaning in the comment at the field in the Slang struct, in the same commit.
3. Never take a component of a direction or colour that is copied whole into a second pass (`sun_frame`, `caster`,
   `light_frame`): the copy carries your value along.

## Components with two meanings (read by hand at 1e2b7bcb)

| where | meanings | separated by |
|---|---|---|
| optics.slang `P.scale.w`, `P.sensor.xyzw`, `P.view.z`, `P.wb`, `P.misc.xz`, `P.scot.w` | film camera: highlight knee, noise, vignette, sensor response, white balance, seed / eye: rod share, age, pigment, scotopic tint, sample count | `P.dims.z` (1 = eye) |
| app.slang `rp.scale.w` | 0 or 1: sun visibility on / 2, 3: debug views | value |
| app.slang `rp.substrate.w` | above 0: strength of the slope study / below 0: another study site, other shading | sign |
| app.slang `rp.micro.x` | 1: terrain-micro's outputs / 2: those plus coarse talus (a sum of two flags) | value |
| broadleaf.slang, leaves.slang `fr.misc.x` | 1: measured camera / -1: measured caster / 0: neither | sign |
| broadleaf.slang, leaves.slang `fr.leaf.y` | 0 in the camera pass / caster leaf size (m) in the sun map | which pass |
| near.slang `F.sky_w.w` | 1: drawing the sun map (plant-shadows adds 2: the fine one) / unused in the camera pass | value |
| river segments `d.y` | low 3 bits bed code, the rest pool ticks (uint bits in a float) | bits |

Named in merge notes and settled at 1e2b7bcb: `TaaParams.tune.z` = 1 uses vis.motion, `tune.w` = pre-exposure now / last
frame (both kept); `crown_sway` is gone, the conifers' day of year is `F.crowns_v.z`.

## All fields

### `ResolveParams` (apps/stw/shaders/app.slang), written as `apps/stw/src/glue.rs::ResolveParams`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `scale` | rgb: radiance per unit of terrain's shade x pre_exposure; w: sun_vis on | `std::array::from_fn(\|c\| e_ref[c] / (std::f64::consts::PI * a * TERRAIN_SUN_TINT[c]))` engine.rs:126<br>`[k[0], k[1], k[2], if self.sky_vis_debug { 3.0 } else if self.sun_vis_debug.is_some() { 2.0 } else {` engine.rs:2025 | x 8 y 8 z 8 w 18 |
| `sun` | xyz: unit direction to the sun terrain shades with | `sun.as_vec3().extend(std::env::var_os("STW_MINERAL_BRDF").is_some() as u32 as f32).to_array()` engine.rs:2027 | x 20 y 20 z 20 w 3 |
| `sun_w` | rgb: terrain's direct weight S (sun_intensity x tint) | `[sw[0], sw[1], sw[2], 0.0]` engine.rs:2028 | x 21 y 21 z 21 ; **free: w** |
| `sky_w` | rgb: terrain's sky weight K | `[light.sky[0], light.sky[1], light.sky[2], self.talus.is_some() as u32 as f32]` engine.rs:2029 | x 15 y 15 z 15 w 1 |
| `camera` | xyz: camera ECEF (f32) | `v4(cam.pos)` engine.rs:2030<br>`= [rp.camera[0], rp.camera[1], rp.camera[2], (2.0 * (cam.fov_y * 0.5).tan() / self.height as f64) as` engine.rs:2203 | x 21 y 21 z 21 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `substrate` | local camera ECEF, study strength | `if std::env::var_os("STW_OLYMPUS_SUBSTRATE").is_some() { std::env::var("STW_COLLUVIAL").ok().and_the` engine.rs:1497<br>`(cam.pos - if self.substrate < 0.0 { DVec3::new(-1792705.4163, -4508175.0420, 4130999.5820) } else {` engine.rs:2032<br>`substrate.create_view(&Default::default())` glue.rs:282 | x 5 y 5 z 5 w 12 |
| `micro` | x: 2 coarse talus, 1 applies terrain_micro's outputs (--micro); y: 1 applies materials' (--materials); z: 1 applies light.sky_vis to the sky term (lighting-gi-0010), w: 1 | `micro` engine.rs:1434<br>`[(self.micro.is_some() as u32 + self.coarse_talus as u32) as f32, self.materials.is_some() as u32 as` engine.rs:2037<br>`micro` glue.rs:280 | x 7 y 1 z 1 w 1 |
| `snow` | x: 1 mixes snow_ice.surface over terrain's shade (--snow) | `snow` engine.rs:1434<br>`[self.snow.is_some() as u32 as f32, snow_depth_m, damp, snow_depth_m - base_depth_m]` engine.rs:2038<br>`snow` glue.rs:280 | x 5 y 3 z 2 w 2 |
| `trees` | x: 1 shades trees_broadleaf.surface where drawn (--trees); y: 1 reads grass.surface (--grass); z: 1 mixes trees_conifer.stand (--forest); w: 1 mixes shrubs.surface (--shr | `trees` engine.rs:1434<br>`[self.trees.is_some() as u32 as f32, self.grass.is_some() as u32 as f32, self.forest.is_some() as u3` engine.rs:2039<br>`trees` glue.rs:280 | x 3 y 6 z 8 w 1 |
| `rock` | x: 1 unmixes terrain's albedo with geology.rock (--rock); y: 1 shows the rock cover (debug), z: cell-mean exposure, w: trial reflectance lift | `[self.geology.is_some() as u32 as f32, self.rock_debug as f32, self.geology.as_ref().is_some_and(\|g` engine.rs:2040<br>`rock` glue.rs:280 | x 2 y 2 z 1 w 2 |
| `rock_rgb` | per lithology id: rock albedo end member (linear rgb), w 1 where measured | `self.geology.as_ref().map(\|g\| g.end_members).unwrap_or([[0.0; 4]; 9])` engine.rs:2041 | x 4 y 4 z 4 w 2 |
| `sun_h_info` | atmosphere-0017: x step (m), y camera height above the atmosphere's ground (m), z 1 on, w \|camera\| (m) | `[glue::SUN_H_STEP_M as f32, ns.height_m as f32, self.sun_height as u32 as f32, cam.pos.length() as f` engine.rs:2042 | x 1 y 1 z 1 w 1 |
| `sun_h` | rgb: direct sun at heights 0, step, ... over the sun at the ground | `self.sun_cache.map(\|c\| c.5).unwrap_or([[1.0, 1.0, 1.0, 0.0]; glue::SUN_H_N])` engine.rs:2058 | x 2 y 2 z 2 ; **free: w** |
| `block_local` |  | `if self.ground_grain { self.blocks.as_ref().map_or([0.0, 0.0, 0.0, 1.0], \|b\| (cam.pos - b.origin).` engine.rs:2045 | x 2 y 2 z 2 w 5 |
| `sky_lobe` |  | `sky_lobe` engine.rs:2016 | x 9 y 9 z 9 ; **free: w** |
| `sky_rest` |  | `sky_rest` engine.rs:2016 | x 1 y 1 z 1 w 1 |
| `roots` |  | `= t.root_contacts()` engine.rs:2087 | x 1 y 1 z 1 w 2 |
| `woodland_offset` |  |  | w 2 ; **free: xyz** |
| `woodland` |  | `stw_grass::Woodland::default()` engine.rs:2017<br>`= floor.update(cam.pos)` engine.rs:2091 | **free: xyzw** |
| `duff` | xyz: ECEF camera residual from the whole metre, w: enable | `(cam.pos - cam.pos.as_vec3().floor().as_dvec3()).as_vec3().extend(self.forest_floor as u32 as f32).t` engine.rs:2018 | x 6 y 6 z 6 w 1 |
| `runoff` |  | `runoff` engine.rs:1434<br>`[0.; 4]` engine.rs:2022<br>`runoff.unwrap_or(&substrate).create_view(&Default::default())` glue.rs:281 | x 1 y 1 z 1 w 4 |
| `runoff_e` |  | `[0.; 4]` engine.rs:2023<br>`= self .east .as_vec3() .extend(1.0 / (N as f32 * DX as f32)) .to_array()` runoff.rs:484 | x 1 y 1 z 1 w 1 |
| `runoff_n` |  | `[0.; 4]` engine.rs:2023<br>`= self.north.as_vec3().extend(t as f32).to_array()` runoff.rs:489 | x 1 y 1 z 1 w 1 |
| `rain` |  | `[0.; 4]` engine.rs:2023<br>`rate(rain)` runoff.rs:387<br>`= [strength as f32, t as f32, params.runoff_e[3], 0.0]` runoff.rs:493 | x 2 ; **free: yzw** |
| `shower` | wetness, active rain, local seconds, field soil | `[(self.weather.wet_ground(dt_s, rain) * region * rain_edge).max(local.wet * (1. - frozen)), rain / R` engine.rs:2019 | x 3 y 3 z 2 w 2 |

### `PresentParams` (apps/stw/shaders/app.slang), written as `apps/stw/src/glue.rs::PresentParams`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `dims` | source w, h, target w, h | `[self.src.0, self.src.1, w, h]` glue.rs:687 | x 3 y 3 z 2 w 2 |
| `text` | columns, rows, pixel scale (0 = no overlay), target encodes sRGB | `[COLS as u32, ROWS as u32, scale, self.srgb as u32]` glue.rs:687 | x 2 y 1 z 1 w 1 |

### `BlockFrame` (apps/stw/shaders/blocks.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `offset` |  |  | x 1 y 1 z 1 w 1 |
| `sun` |  |  | x 1 y 1 z 1 w 1 |
| `sky` |  |  | x 1 y 1 z 1 ; **free: w** |
| `up` |  |  | x 1 y 1 z 1 w 4 |
| `draw` |  |  | **free: xyzw** |
| `anchor` |  |  | y 1 z 1 w 1 ; **free: x** |
| `detail` |  |  | y 1 ; **free: xzw** |
| `origin` |  |  | y 1 z 1 w 1 ; **free: x** |

### `Block` (apps/stw/shaders/blocks.slang), written as `layers/terrain-micro/src/talus_pass.rs::GpuBlock`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `p` |  | `(b.centre - centre).as_vec3().to_array()` talus_pass.rs:343 | x 2 y 2 z 2 w 4 |
| `x` |  |  | x 153 y 153 z 153 w 156 |
| `y` |  |  | x 137 y 137 z 137 w 138 |
| `z` |  |  | x 76 y 76 z 76 w 78 |
| `rho` |  |  | x 3 y 3 z 3 w 10 |
| `water` |  |  | x 1 y 1 z 1 w 1 |

### `Flurry` (apps/stw/shaders/snowfall.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `east` | w carries east wind, north wind and seconds |  | x 3 y 3 z 3 w 3 |
| `north` | w carries east wind, north wind and seconds |  | x 3 y 3 z 3 w 3 |
| `up` | w carries east wind, north wind and seconds |  | x 10 y 10 z 10 w 3 |
| `screen` | resolution, near plane and focal length in pixels |  | x 7 y 7 z 1 w 7 |
| `habit` | diameter mm, terminal speed, flutter m, extinction per metre |  | x 3 y 1 z 2 w 3 |
| `light` | pre-exposed scatter and density |  | x 4 y 4 z 4 w 1 |
| `origin` | ECEF metres modulo side, then side |  | x 1 y 1 z 1 w 1 |
| `band` |  |  | x 3 y 3 z 3 w 3 |
| `amplitude` |  |  | x 3 y 3 z 3 w 12 |
| `transport` |  |  | x 2 y 2 z 2 w 1 |
| `sun` | sun.w is precipitation depth in metres |  | x 4 y 4 z 4 w 2 |
| `direct` | sun.w is precipitation depth in metres |  | x 4 y 4 z 4 w 1 |
| `bed` |  |  | x 2 y 2 z 2 w 3 |
| `shower` |  |  | x 1 y 1 z 1 w 1 |
| `particle_sources` |  |  | x 1 y 1 z 1 w 1 |
| `source` |  |  | x 2 y 2 z 2 w 2 |

### `AtmosphereGpu` (layers/atmosphere/shaders/atmosphere.slang), written as `layers/atmosphere/src/params.rs::AtmosphereGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `rayleigh` | rgb: scattering at density 1 (1/km); w: analytic scale height (km, unused) | `km(p.rayleigh_scattering, p.rayleigh_scale_height_m * 1e-3)` params.rs:387 | x 3 y 3 z 3 ; **free: w** |
| `mie_sca` | rgb: scattering at density 1 (1/km); w: analytic scale height (km, unused) | `km(p.mie_scattering, p.mie_scale_height_m * 1e-3)` params.rs:388 | x 2 y 2 z 2 ; **free: w** |
| `mie_ext` | rgb: extinction at density 1 (1/km); w: Henyey-Greenstein g | `km(p.mie_extinction, p.mie_g)` params.rs:389 | x 2 y 2 z 2 ; **free: w** |
| `ozone` | rgb: absorption at density 1 (1/km); w: analytic peak altitude (km, unused) | `km(p.ozone_absorption, p.ozone_peak_m * 1e-3)` params.rs:390 | x 2 y 2 z 2 ; **free: w** |
| `misc` | xyz: aerosol forward-peak fraction (delta-M, atmosphere-0009); w: analytic ozone half width (km, unused) | `{ let f = p.mie_forward_fraction(); [f[0], f[1], f[2], p.ozone_half_width_m * 1e-3] }` params.rs:391 | x 4 y 4 z 4 ; **free: w** |
| `radii` | x: bottom radius (km); y: top radius (km); z: ground altitude above sea level (km) | `[ p.bottom_radius_m * 1e-3, (p.top_radius_m() * 1e-3) as f32, p.ground_altitude_m * 1e-3, 0.0, ]` params.rs:395 | x 46 y 16 ; **free: zw** |
| `steps` | x: transmittance samples; y: multiscatter samples per ray Density table: node k at k km above the local ground: x ln Rayleigh density (1 at sea level), y ln aerosol densi | `[transmittance_steps, multiscatter_steps, 0, 0]` params.rs:401 | x 2 y 1 ; **free: zw** |
| `profile` | Density table: node k at k km above the local ground: x ln Rayleigh density (1 at sea level), y ln aerosol density (1 at the ground), z ozone density (1 at the peak). | `p.density_nodes()` params.rs:402 | x 4 y 4 z 4 w 4 |
| `column` | Vertical column (km x relative density) from the ground to node k, per component as in `profile` (column_nodes in src/params.rs). | `column_nodes(&p.density_nodes())` params.rs:403 | x 1 y 1 z 1 ; **free: w** |
| `band_ray` | xyz: band factors on Rayleigh / aerosol scattering for scattered light only (AtmosphereParams::scattering_band, atmosphere-0014); extinction unchanged. | `{ let b = p.scattering_band[0]; [b[0], b[1], b[2], 0.0] }` params.rs:404 | x 1 y 1 z 1 ; **free: w** |
| `band_mie` |  | `{ let b = p.scattering_band[1]; [b[0], b[1], b[2], 0.0] }` params.rs:405 | x 1 y 1 z 1 ; **free: w** |

### `SkyFrame` (layers/atmosphere/shaders/atmosphere_frame.slang), written as `layers/atmosphere/src/sky_pass.rs::SkyFrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `up` | xyz: unit up at the camera; w: camera height above the local ground (km), clamped 10 m under the top | `DVec3::Z` sky_pass.rs:107<br>`v4(up, h_km)` sky_pass.rs:184 | x 15 y 15 z 15 w 3 |
| `east` | xyz: unit horizontal direction towards the sun's azimuth | `v4(east, u)` sky_pass.rs:185 | x 3 y 3 z 3 w 1 |
| `north` | xyz: cross(up, east) | `v4(north, v)` sky_pass.rs:186 | x 3 y 3 z 3 w 1 |
| `sun` | xyz: unit direction to the sun; w: cos sun zenith | `v4(sun, sun.dot(up))` sky_pass.rs:187 | x 12 y 12 z 12 w 4 |
| `solar` | rgb: TOA solar irradiance (W m^-2) times lut_scale; w: lut_scale (= pre_exposure) | `[(f.solar_irradiance[0] * s) as f32, (f.solar_irradiance[1] * s) as f32, (f.solar_irradiance[2] * s)` sky_pass.rs:188 | x 10 y 10 z 10 w 8 |
| `twilightDir` |  |  | x 2 y 2 z 2 w 2 |
| `twilightLight` |  |  | x 2 y 2 z 2 w 3 |
| `twilightEast` |  |  | x 2 y 2 z 2 ; **free: w** |
| `twilightNorth` |  |  | x 2 y 2 z 2 ; **free: w** |
| `albedo` | rgb: regional mean ground albedo (ADR 0016) | `[f.ground_albedo[0], f.ground_albedo[1], f.ground_albedo[2], 0.0]` sky_pass.rs:193 | x 4 y 4 z 4 ; **free: w** |
| `cam` | x: camera height above the local ground (km, not clamped); y: samples of the per-pixel march beyond the froxels; z: segments of the sky march above the atmosphere | `[(f.height_m.max(0.0) * 1e-3) as f32, st.ap_pixel_steps.max(1) as f32, st.orbit_sky_steps.max(2) as ` sky_pass.rs:194 | x 11 y 2 z 1 ; **free: w** |
| `size` | xy: render size; z: sky-view ray samples; w: 1 = compute the SH9 sums | `[f.width, f.height, st.steps, st.sh9 as u32]` sky_pass.rs:195 | x 4 y 4 z 1 w 1 |

### `OpticsParams` (layers/camera-optics/shaders/optics.slang), written as `layers/camera-optics/src/pass.rs::OpticsParams`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `dims` | x width, y height, z mode (0 camera, 1 eye), w frame index | `[w, h, 0, frame as u32]` pass.rs:340<br>`[2] = 1` pass.rs:380 | x 9 y 10 z 4 w 4 |
| `misc` | x noise seed, y blur radius px (0 = none), z glare source count, w camera look (0 off, 1 on) | `= [c.seed, r, 0, 0]` pass.rs:352<br>`[3] = 1` pass.rs:371<br>`= [0, r, n as u32, 0]` pass.rs:381 | x 4 y 1 z 1 w 1 |
| `scale` | x 1/pre_exposure, y camera: 683/L_sat; eye: cone scale m_c / display peak, z blur sigma px, w highlight knee | `= [(1.0 / pre_exposure) as f32, (KM_PHOTOPIC / c.settings.saturation_luminance()) as f32, sigma as f` pass.rs:353<br>`= [(1.0 / pre_exposure) as f32, (mc / e.display.peak_cd_m2) as f32, sigma as f32, 0.8]` pass.rs:383 | x 2 y 2 z 7 w 1 |
| `scot` | xyz scotopic cd/m^2 per unit Rec.709 radiance, w eye: rod scale m_r / display peak | `v4(SCOTOPIC_FROM_REC709, 0.0)` pass.rs:341<br>`[3] = (mr / e.display.peak_cd_m2) as f32` pass.rs:384 | x 1 y 1 z 1 w 1 |
| `sensor` | x full-well electrons at this ISO, y read noise e-, z vignetting on (1/0), w eye age | `= [fwc as f32, c.read_noise_e as f32, if c.vignetting { 1.0 } else { 0.0 }, resp]` pass.rs:361<br>`= [0.0, 0.0, 0.0, e.age as f32]` pass.rs:385 | x 1 y 1 z 1 w 5 |
| `view` | x tan(half fov y), y aspect (w/h), z eye pigmentation p, w S:P ratio of glare light | `[tan_half as f32, w as f32 / h as f32, 0.0, SP_RATIO_D65 as f32]` pass.rs:342<br>`[2] = e.pigmentation as f32` pass.rs:386 | x 3 y 1 z 2 w 1 |
| `wb` | xyz white-balance gains (camera) / scotopic tint (eye, luminance 1), w camera: deep-shadow chroma on (1/0) | `= v4(wb, if c.shadow_chroma { 1.0 } else { 0.0 })` pass.rs:366<br>`= v4(rgb_from_xy(e.scotopic_tint_xy), 0.0)` pass.rs:387 | x 2 y 2 z 2 w 3 |
| `cam_fwd` | xyz camera basis in any frame shared with glare_dir | `v4(view.forward, 0.0)` pass.rs:343 | x 3 y 3 z 3 ; **free: w** |
| `cam_right` |  | `v4(view.right, 0.0)` pass.rs:344 | x 1 y 1 z 1 ; **free: w** |
| `cam_up` |  | `v4(view.up, 0.0)` pass.rs:345 | x 1 y 1 z 1 ; **free: w** |
| `glare_dir` | xyz unit direction to source, w illuminance at the eye (lux) | `[k] = v4(g.dir, g.illuminance_lux)` pass.rs:389 | x 1 y 1 z 1 w 1 |
| `glare_rgb` | xyz luminance-normalised colour of the source | `[k] = v4(g.rgb, 0.0)` pass.rs:390 | x 1 y 1 z 1 ; **free: w** |
| `lens` | camera: xyz lensfun pa vignetting k1 k2 k3 (r = 1 at the half-diagonal), w on (1/0) | `= v4(k, 1.0)` pass.rs:368 | x 1 y 1 z 1 w 1 |
| `look` | camera look (misc.w = 1): x grade power, y grade saturation, z display dither on (1/0), w exposure offset, stops | `None` pass.rs:226<br>`= [l.grade_power, l.grade_saturation, if l.dither { 1.0 } else { 0.0 }, l.exposure_stops]` pass.rs:372 | x 3 y 1 z 1 w 2 |
| `look_hl` | camera look highlight shoulder: x start, y end (stops over grey after the look's exposure), z strength (0 = off), w unused | `= [l.highlight[0], l.highlight[1], l.highlight[2], 0.0]` pass.rs:373 | x 1 y 1 z 2 ; **free: w** |
| `moon` | apparent unit direction, angular radius (radians), zero disables | `None` pass.rs:505<br>`= v4(dir, radius)` pass.rs:529 | x 2 y 2 z 2 w 4 |
| `focus` | inverse near, focus diopters, sigma per diopter, unused | `= [self.near_m.recip() as f32, self.focus_diopters as f32, sigma as f32, 0.0]` pass.rs:526 | x 1 y 1 z 3 ; **free: w** |

### `CelestialGpu` (layers/celestial/shaders/celestial_sky.slang), written as `layers/celestial/src/sky_pass.rs::CelestialGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `icrs_x` | rows of the ICRS (epoch) -> world rotation, xyz |  | x 2 y 2 z 2 ; **free: w** |
| `icrs_y` |  |  | x 2 y 2 z 2 ; **free: w** |
| `icrs_z` |  |  | x 2 y 2 z 2 ; **free: w** |
| `aberration` | xyz: observer velocity / c (annual + diurnal), world frame; w: star sigma (px) | `v4(sky.aberration_at(cam), STAR_SIGMA_PX as f64)` sky_pass.rs:281 | x 1 y 1 z 1 w 2 |
| `up` | xyz: geodetic up at the camera; w: refraction scale (P/101 kPa x 283 K/T), ~0 in space | `v4(up, refraction::standard_scale(h))` sky_pass.rs:282 | x 2 y 2 z 2 w 2 |
| `forward` | xyz: camera forward; w: unused | `v4(camera_forward(&f.view_proj), 0.0)` sky_pass.rs:283 | x 1 y 1 z 1 ; **free: w** |
| `pix` | x, y: pixel size in tangent units (pixel solid angle = x y cos^3 off-axis); z, w: width, height | `[sx as f32, sy as f32, f.width as f32, f.height as f32]` sky_pass.rs:284 | x 3 y 3 z 4 w 4 |
| `sun` | xyz: unit direction to the Sun's centre (true, topocentric); w: angular radius (rad) | `v4(sky.sun_dir_from(cam), sky.sun_angular_radius(cam))` sky_pass.rs:285 | x 3 y 3 z 3 w 3 |
| `sun_poly` | rgb: radiance polynomial in mu, coefficient k (W m^-2 sr^-1), Neckel and Labs limb darkening | `sun_poly` sky_pass.rs:278 | x 2 y 2 z 2 ; **free: w** |
| `moon` | xyz: unit direction to the Moon's centre; w: angular radius (rad) | `v4(sky.moon_dir_from(cam), r_moon)` sky_pass.rs:287 | x 3 y 3 z 3 w 3 |
| `moon_sun` | xyz: unit direction from the Moon to the Sun | `v4(moon_sun, 0.0)` sky_pass.rs:288 | x 1 y 1 z 1 ; **free: w** |
| `moon_k` | rgb: Lommel-Seeliger radiance scale: L = k mu0 / (mu0 + mu) | `[(e_moon[0] * k) as f32, (e_moon[1] * k) as f32, (e_moon[2] * k) as f32, 0.0]` sky_pass.rs:289 | x 1 y 1 z 1 ; **free: w** |
| `misc` | x: pre_exposure; y: 1 / Milky Way storage scale; z: output clamp; w: zenith airglow | `[f.pre_exposure as f32, (1.0 / MILKY_WAY_SCALE) as f32, OUTPUT_CLAMP, AIRGLOW as f32]` sky_pass.rs:290 | x 1 y 1 z 3 w 2 |
| `counts` | x: star count | `[star_count, 0, 0, 0]` sky_pass.rs:291 | **free: xyzw** |
| `phase` |  | `phase` sky_pass.rs:278 | x 1 y 1 z 1 w 1 |
| `amplitude` |  | `amplitude` sky_pass.rs:278 | x 2 y 1 z 1 w 1 |

### `StarGpu` (layers/celestial/shaders/celestial_sky.slang), written as `layers/celestial/src/sky_pass.rs::StarGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `dir` |  | `[d.x as f32, d.y as f32, d.z as f32, 0.0]` sky_pass.rs:316 | x 1 y 1 z 1 ; **free: w** |
| `rgb` |  | `[e[0] as f32, e[1] as f32, e[2] as f32, 0.0]` sky_pass.rs:316 | x 17 y 17 z 17 w 16 |

### `ClParamBlock` (layers/clouds/shaders/clouds_common.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `v` |  |  | x 1 y 1 z 1 w 1 |

### `ClipFrame` (layers/clouds/shaders/clipmap.slang), written as `layers/clouds/src/clipmap.rs::ClipFrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `ga` | xyz: frame anchor a (unit, ECEF); w: R0 (gnomonic radius, m) | `[0.0; 4]` clipmap.rs:499<br>`= [f.a.x as f32, f.a.y as f32, f.a.z as f32, R0 as f32]` clipmap.rs:515 | x 2 y 2 z 2 w 2 |
| `ge` | xyz: east e at the anchor; w: dot(camera, a) (m) | `[0.0; 4]` clipmap.rs:500<br>`= [f.e.x as f32, f.e.y as f32, f.e.z as f32, ca as f32]` clipmap.rs:516 | x 2 y 2 z 2 w 1 |
| `gn` | xyz: north n at the anchor; w: dot(camera, e) / dot(camera, a) | `[0.0; 4]` clipmap.rs:501<br>`= [f.n.x as f32, f.n.y as f32, f.n.z as f32, tx as f32]` clipmap.rs:517 | x 2 y 2 z 2 w 2 |
| `misc` | x: dot(camera, n) / dot(camera, a); y: level count (0 = clipmap off); z: 1 / v_0; w: blend start (fraction of the box) | `[0.0, 0.0, (1.0 / s.v0_m) as f32, s.blend_start]` clipmap.rs:502<br>`[0] = ty as f32` clipmap.rs:518<br>`[1] = nlev as f32` clipmap.rs:519 | x 2 y 1 z 2 w 1 |
| `shell` | x: lowest base, y: highest top (m above the ellipsoid); z: camera height (m); w: unused | `[shell.0 as f32, shell.1 as f32, h_cam as f32, 0.0]` clipmap.rs:503 | x 1 y 1 z 1 ; **free: w** |
| `qual` | x: most levels a sample may be coarser than its footprint level; y: a level up to this one is always fine enough (the density has no detail below ~50 m) | `[s.max_coarsening, s.fine_level as f32, 0.0, 0.0]` clipmap.rs:504 | x 1 y 1 ; **free: zw** |

### `CloudFrame` (layers/clouds/shaders/clouds_frame.slang), written as `layers/clouds/src/pass.rs::CloudFrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `prev_delta` | xyz: camera now minus camera before (m); w: 1 = history valid Ray shells, each an ellipsoid (a + z, a + z, b + z) intersected in coordinates where it is a sphere (z axis  | `[delta.x as f32, delta.y as f32, delta.z as f32, valid]` pass.rs:490 | x 1 y 1 z 1 w 1 |
| `shell_bot` | Ray shells, each an ellipsoid (a + z, a + z, b + z) intersected in coordinates where it is a sphere (z axis scaled by s = (a + z) / (b + z)): x = A - r', y = A + r' (A =  | `sb` pass.rs:491 | x 1 y 1 z 1 w 1 |
| `shell_bot_up` |  | `sbu` pass.rs:492 | x 1 y 1 z 1 w 1 |
| `shell_top` |  | `stp` pass.rs:493 | x 1 y 1 z 1 w 1 |
| `shell_top_up` |  | `stu` pass.rs:494 | x 1 y 1 z 1 w 1 |
| `shell_gnd` |  | `sg` pass.rs:495 | x 1 y 1 z 1 w 1 |
| `shell_gnd_up` |  | `sgu` pass.rs:496 | x 1 y 1 z 1 w 2 |
| `cam` | x: camera height above the ellipsoid (m); y: D_near (m); z: pixel angle at march resolution (rad); w: golden-ratio phase of the frame, 0..1 (from f64) | `[h as f32, d_near as f32, (2.0 * (f.fov_y_rad * 0.5).tan() / mh as f64) as f32, jitter]` pass.rs:497 | x 2 y 2 z 1 w 3 |
| `ctl` | x: temporal blend alpha; y: pre_exposure now / before; z: far steps max; w: near steps max | `[st.alpha, pre_ratio as f32, st.far_steps as f32, st.near_steps as f32]` pass.rs:498 | x 2 y 1 z 4 w 3 |
| `light` | x: sun samples; y: octave count; z: weight of the high-camera ambient (0 = atmosphere SH9 at the camera); w: column refetch distance (m) | `[st.sun_samples as f32, p.ms_octave_count as f32, smoothstep(10_000.0, 15_000.0, h) as f32, st.refet` pass.rs:499 | x 1 y 1 z 3 w 1 |
| `ms` | Wrenninge a, b, c; w: ice asymmetry g | `[p.ms_octaves[0], p.ms_octaves[1], p.ms_octaves[2], p.ice_g]` pass.rs:500 | x 3 y 3 z 1 w 3 |
| `drop` | x, y: droplet diameter land, ocean (um); z: mode (0 temporal, 1 converged reference, 2 no history); w: reference sample index | `[2.0 * p.r_eff_liquid_um[0], 2.0 * p.r_eff_liquid_um[1], index, sample]` pass.rs:501 | x 1 y 1 z 3 w 1 |
| `light2` | x: sun-sample footprint scale (footprint = max(view footprint, x * sample spacing)); y: far update interleave (1, or 4 = one pixel per 2 x 2 block per frame); z: interlea | `[st.sun_fp_scale, if st.mode == MarchMode::Temporal { st.far_interleave as f32 } else { 1.0 }, (self` pass.rs:502 | x 1 y 2 z 1 w 1 |
| `size` | xy: march size; zw: render size clouds-0011 regional shells, tier k: reg[4k] bottom, reg[4k + 1] bottom up, reg[4k + 2] top, reg[4k + 3] top up (as shell_*); region: xy t | `[mw, mh, f.width, f.height]` pass.rs:503 | x 5 y 5 z 2 w 2 |
| `reg` | clouds-0011 regional shells, tier k: reg[4k] bottom, reg[4k + 1] bottom up, reg[4k + 2] top, reg[4k + 3] top up (as shell_*); region: xy tier radii (m), zw 1 where the ti |  | x 8 y 8 z 8 w 8 |
| `region` |  | `region` pass.rs:488 | x 2 y 2 z 1 w 1 |
| `thick` | clouds-0012: x = 1 for thick-cloud lighting (diffusion term, surface search); z: base vprob; w: diffusion k | `[if st.thick_light { 1.0 } else { 0.0 }, 0.0, st.base_vprob, st.diff_k]` pass.rs:506 | x 5 z 1 w 2 ; **free: y** |
| `orbit` | clouds-0021: x = footprint (m) of full independent-column compositing (0 = off); y = 1: slab multiple scattering at every footprint (without thick) | `[st.ica_fp_m, if st.slab_near { 1.0 } else { 0.0 }, 0.0, 0.0]` pass.rs:507 | x 1 y 1 ; **free: zw** |

### `ShadowFrame` (layers/clouds/shaders/shadow.slang), written as `layers/clouds/src/shadow.rs::ShadowFrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `o0` | xyz: a point on the line of texel (0, 0), camera-relative; w: footprint (m) | `v4(o0, texel * set.fp_texels)` shadow.rs:545 | x 2 y 2 z 2 w 1 |
| `du` | xyz: step between texel columns; w: rc (sphere radius at the camera: R + h_cam) | `v4(m.axis_u * texel, r_gauss + h_cam)` shadow.rs:546 | x 2 y 2 z 2 w 1 |
| `dv` | xyz: step between texel rows; w: h_cam | `v4(m.axis_v * texel, h_cam)` shadow.rs:547 | x 2 y 2 z 2 w 1 |
| `s` | xyz: unit direction to the sun; w: most march steps per layer | `v4(b.sun, set.steps as f64)` shadow.rs:548 | x 6 y 6 z 6 w 1 |
| `up` | xyz: up at the camera; w: 0 | `v4(up, 0.0)` shadow.rs:549 | x 2 y 2 z 2 ; **free: w** |
| `zr` | x: shell bottom, y: shell top (m above the ellipsoid); z: strength; w: longest march step (m) | `[shell.0 as f32, shell.1 as f32, b.strength as f32, set.max_step_m as f32]` shadow.rs:550 | x 1 y 1 z 1 w 1 |
| `rows` | x: first row, y: row count, z: march grid size, w: output scale | `[row0, rows, grid, scale]` shadow.rs:551 | x 2 z 9 w 5 ; **free: y** |

### `FadeFrame` (layers/clouds/shaders/shadow.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `pu` | previous map's u = pu.x u + pu.y v + pu.z; w: weight of the new map |  | x 1 y 1 z 1 w 1 |
| `pv` | previous map's v, the same way |  | x 1 y 1 z 1 ; **free: w** |

### `Frame` (layers/ecology/shaders/season_surface.slang), written as `layers/ecology/src/season.rs::Frame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `camera` | xyz ECEF, w radians per pixel | `cam.pos` engine.rs:2444<br>`= [rp.camera[0], rp.camera[1], rp.camera[2], (2.0 * (cam.fov_y * 0.5).tan() / self.height as f64) as` engine.rs:2203<br>`v3(f.camera_ecef.as_vec3().to_array(), f.px_angle as f32)` season.rs:138 | x 1 y 1 z 1 w 1 |
| `sun` | xyz direction to the sun, w day of year | `sun` engine.rs:2443<br>`v3(f.sun_dir.as_vec3().to_array(), doy)` season.rs:139<br>`= [s.x as f32, s.y as f32, s.z as f32, o.bisect_px]` pass.rs:322 | x 1 y 1 z 1 w 3 |
| `sun_w` |  | `v3(f.sun_w, 0.0)` season.rs:140<br>`= [f.sun_w[0], f.sun_w[1], f.sun_w[2], NORMAL_SPAN_PX]` pass.rs:543 | x 1 y 1 z 1 ; **free: w** |
| `sky_w` |  | `v3(f.sky_w, 0.0)` season.rs:141<br>`= [f.sky_w[0], f.sky_w[1], f.sky_w[2], if f.sky_vis { if f.sky_bounce { 2.0 } else { 1.0 } } else { ` pass.rs:544 | x 1 y 1 z 1 ; **free: w** |
| `seed` | xyz seed, w communities | `[0x4155_5455, 0x4d4e_0130, 0x5745_4153, communities().len() as u32]` season.rs:142 | x 1 y 1 z 1 w 2 |

### `Frame` (layers/flowers/shaders/flowers.slang), written as `layers/flowers/src/pass.rs::FrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `anchor_rel` | xyz anchor minus camera (ECEF, m); w pixels per radian | `col(r, ppr)` pass.rs:291 | x 5 y 5 z 5 w 2 |
| `basis_e` |  |  | x 2 y 2 z 2 ; **free: w** |
| `basis_n` |  |  | x 2 y 2 z 2 ; **free: w** |
| `basis_u` |  |  | x 4 y 4 z 4 ; **free: w** |
| `sun` | xyz unit sun (ECEF) | `col(f.sun, 0.0)` pass.rs:293 | x 3 y 3 z 3 ; **free: w** |
| `sun_w` | rgb terrain's direct weight S | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0]` pass.rs:294 | x 3 y 3 z 3 ; **free: w** |
| `sky_w` | rgb terrain's sky weight K | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0]` pass.rs:295 | x 3 y 3 z 3 ; **free: w** |
| `l2f` | anchor-local (east, north) metres -> finest units, row-major 2x2 | `[m.x_axis.x as f32, m.y_axis.x as f32, m.x_axis.y as f32, m.y_axis.y as f32]` pass.rs:296 | x 2 y 2 z 1 w 1 |
| `window` | bloom window: texels, shift, first dI, first dJ | `[WINDOW as i32, WINDOW_SHIFT as i32, at(cur.window.ci, i0), at(cur.window.cj, j0)]` pass.rs:297 | x 1 y 1 z 1 w 1 |
| `cell0` | anchor finest i, j; plants; species | `[i0 as u32, j0 as u32, cur.plants.len() as u32, SPECIES.len() as u32]` pass.rs:298 | x 1 y 1 z 1 w 1 |
| `lod` | plants whole inside x, none beyond y (m); drifts fade z to w (m) | `if std::env::var_os("STW_FLOWERS_FAR").is_some() { [0.0, 0.01, FAR_M[0], FAR_M[1]] } else { [R0_M, R` pass.rs:301 | x 1 y 1 z 1 w 1 |
| `wind` | xyz unused, w debug view | `[0.0; 4]` pass.rs:302 | **free: xyzw** |
| `wind_field` | layers/wind | `f.wind_field` pass.rs:303 | x 2 y 2 z 2 w 2 |

### `Species` (layers/flowers/shaders/flowers.slang), written as `layers/flowers/src/pass.rs::SpeciesGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `rgbt` |  | `s.rgbt` pass.rs:173 | x 9 y 9 z 9 w 1 |
| `drift` | plants per m^2 in a drift, noise threshold, edge half width, form | `[s.density, threshold(s.drift_share), EDGE, s.form as u32 as f32]` pass.rs:173 | x 2 y 2 z 2 w 2 |
| `flower` | projected flower area per plant at 10, 35, 80 deg elevation (m^2), stem height | `flower` pass.rs:173 | x 1 y 2 z 1 w 2 |
| `green` | same for leaves and stems, salt | `[s.green[0], s.green[1], s.green[2], s.green_t * LIVE_TRANS]` species.rs:148 | x 1 y 2 z 2 w 2 |

### `Plant` (layers/flowers/shaders/flowers.slang), written as `layers/flowers/src/place.rs::Plant`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `pos` | xyz root (anchor-local), scale | `[l.x as f32, l.y as f32, (z - h_ref) as f32 - 0.012, scale]` place.rs:226 | x 8 y 8 z 7 w 5 |
| `pose` | yaw, lean east, lean north, 0 | `[r(g[1]) * std::f32::consts::TAU, (r(g[2]) - 0.5) * 0.35, (r(g[3]) - 0.5) * 0.35, 0.0]` place.rs:227 | x 2 y 1 z 1 ; **free: w** |
| `info` | species, variant, hash, 0 | `[k as u32, h[3] % VARIANTS as u32, g[0] ^ g[3], 0]` place.rs:228 | x 3 y 2 z 4 ; **free: w** |

### `NicheFrame` (layers/geology/shaders/rock_niche_frame.slang), written as `layers/geology/src/niche.rs::NicheFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `n_ja` | joint set A: normal (ECEF, unit), w its phase at the camera (m, mod 128) | `= phase(n_ja, SPACING_JA)` lib.rs:600<br>`ph(n_ja, SPACING_JA)` niche.rs:48 | x 2 y 2 z 2 w 1 |
| `n_jb` | joint set B: normal, w phase at the camera (m, mod 224) | `= phase(n_jb, SPACING_JB)` lib.rs:601<br>`ph(n_jb, SPACING_JB)` niche.rs:49 | x 2 y 2 z 2 w 1 |
| `up` | the regional vertical (ECEF, unit) | `[up.x as f32, up.y as f32, up.z as f32, 0.0]` niche.rs:50 | x 1 y 1 z 1 ; **free: w** |
| `cam_q` | the camera's planet-fixed lattice point (units of 2^-8 m) | `= [qf.x as i32, qf.y as i32, qf.z as i32, 0]` lib.rs:594<br>`[q[0], q[1], q[2], 0]` niche.rs:51 | x 1 y 1 z 1 ; **free: w** |
| `cam_sub` | and its remainder in [0, 1) per axis | `= [(q.x - qf.x) as f32, (q.y - qf.y) as f32, (q.z - qf.z) as f32, 0.0]` lib.rs:595<br>`[sub[0] as f32, sub[1] as f32, sub[2] as f32, 0.0]` niche.rs:52 | x 1 y 1 z 1 ; **free: w** |
| `warp_s` | octave seeds of the two noise slots the cracks use: warp (slot 0) | `seeds[2 * QZ_SLOT_WARP]` niche.rs:53 | x 1 y 1 z 1 ; **free: w** |
| `warp_off` |  | `seeds[2 * QZ_SLOT_WARP + 1]` niche.rs:54 | x 1 y 1 z 1 ; **free: w** |
| `mask_s` | and the crack length mask (slot 19) | `seeds[2 * QZ_SLOT_CRMASK]` niche.rs:55 | x 1 y 1 z 1 ; **free: w** |
| `mask_off` |  | `seeds[2 * QZ_SLOT_CRMASK + 1]` niche.rs:56 | x 1 y 1 z 1 ; **free: w** |

### `RockFrame` (layers/geology/shaders/rock.slang), written as `layers/geology/src/lib.rs::RockFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `cam_ecef` | xyz: camera ECEF (m, f32: only for the cell lookup), w: pixel angle (rad) | `= [cam.pos.x as f32, cam.pos.y as f32, cam.pos.z as f32, pix as f32]` lib.rs:572 | x 1 y 1 z 1 w 2 |
| `dims` | x, y: size; z: debug (1 = cover is f, no mask) | `= [self.shared.width, self.shared.height, self.flat as u32, 0]` lib.rs:573 | x 4 y 4 z 1 ; **free: w** |
| `cam_key` | camera's finest key in f64: face, i, j, w 1 if valid | `= [face, ki.floor() as u32, kj.floor() as u32, ok as u32]` lib.rs:587 | x 1 y 1 z 1 w 1 |
| `cam_frac` | fractions of the camera's i, j | `= [ki.fract() as f32, kj.fract() as f32, 0.0, 0.0]` lib.rs:588 | x 1 y 1 ; **free: zw** |
| `jac_i` | d i / d position at the camera (key units per metre) | `= jac[0]` lib.rs:589 | x 1 y 1 z 1 ; **free: w** |
| `jac_j` |  | `= jac[1]` lib.rs:590 | x 1 y 1 z 1 ; **free: w** |
| `cam_q` | camera ECEF in 2^-8 m units (floor), materials' lattice | `= [qf.x as i32, qf.y as i32, qf.z as i32, 0]` lib.rs:594 | x 1 y 1 z 1 ; **free: w** |
| `cam_sub` | its fraction | `= [(q.x - qf.x) as f32, (q.y - qf.y) as f32, (q.z - qf.z) as f32, 0.0]` lib.rs:595 | x 1 y 1 z 1 ; **free: w** |
| `n_bed` | bed normal (ECEF), w: dot(n, camera - anchor) mod 64 beds (f64 on the CPU) | `= phase(n_bed, SPACING_BED)` lib.rs:599 | x 5 y 5 z 5 w 1 |
| `n_ja` | joint set A normal, w its camera phase mod 64 spacings | `= phase(n_ja, SPACING_JA)` lib.rs:600 | x 2 y 2 z 2 w 1 |
| `n_jb` | joint set B normal, w likewise | `= phase(n_jb, SPACING_JB)` lib.rs:601 | x 2 y 2 z 2 w 1 |
| `up0` | vertical at the anchor (streaks run along it) | `= [up.x as f32, up.y as f32, up.z as f32, 0.0]` lib.rs:602 | x 6 y 6 z 6 ; **free: w** |
| `anchor_rel` | camera - anchor (m, ECEF axes) | `= [rel.x as f32, rel.y as f32, rel.z as f32, 0.0]` lib.rs:603 | x 1 y 1 z 1 ; **free: w** |
| `anchor_q` | anchor in 2^-8 m units | `= [aq.x as i32, aq.y as i32, aq.z as i32, 0]` lib.rs:605 | x 2 y 2 z 2 ; **free: w** |
| `mat_on` | x: 1 evaluates the quartzite material; y: A/B term switches (QZ_OFF_*) | `= [self.material as u32, off, kind, 0]` lib.rs:610 | x 1 y 1 z 3 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `sun` | sun direction (ECEF) | `= [sun[0], sun[1], sun[2], 0.0]` lib.rs:618 | x 1 y 1 z 1 ; **free: w** |
| `sun_w` | terrain's sun weight, w luminance | `= [sun_w[0], sun_w[1], sun_w[2], lum(sun_w)]` lib.rs:619 | w 1 ; **free: xyz** |
| `sky_w` | terrain's sky weight, w luminance | `= [sky_w[0], sky_w[1], sky_w[2], lum(sky_w)]` lib.rs:620 | w 1 ; **free: xyz** |
| `cam_j` | camera - anchor in the block frame (strike, down dip, bed normal), 2^-8 m units (floor) | `= [jf.x as i32, jf.y as i32, jf.z as i32, 0]` lib.rs:615 | x 2 y 2 z 2 ; **free: w** |
| `cam_jsub` | its fraction | `= [(j.x - jf.x) as f32, (j.y - jf.y) as f32, (j.z - jf.z) as f32, 0.0]` lib.rs:616 | x 2 y 2 z 2 ; **free: w** |

### `Frame` (layers/grass/shaders/grass.slang), written as `layers/grass/src/lib.rs::FrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `anchor_rel` | xyz: anchor origin minus camera (ECEF, m); w: px per radian | `{ let r = origin - cam.pos; [r.x as f32, r.y as f32, r.z as f32, px_per_rad as f32 * s.ppr_scale] }` lib.rs:613 | x 7 y 7 z 7 w 10 |
| `basis_e` | anchor ENU basis columns in ECEF (w unused) | `col(basis.x_axis)` lib.rs:617 | x 5 y 5 z 5 ; **free: w** |
| `basis_n` |  | `col(basis.y_axis)` lib.rs:618 | x 5 y 5 z 5 ; **free: w** |
| `basis_u` |  | `col(basis.z_axis)` lib.rs:619 | x 17 y 17 z 17 ; **free: w** |
| `cam_local` | camera in the anchor basis (m); w unused | `[cam_local.x as f32, cam_local.y as f32, cam_local.z as f32, 0.0]` lib.rs:620 | x 3 y 3 z 3 ; **free: w** |
| `window` | (camera cell i - anchor cell i, same j, half window in cells, cell units log2) | `[cam_cell_i as i32, cam_cell_j as i32, half, 6]` lib.rs:621 | x 3 y 3 z 1 ; **free: w** |
| `sun` | xyz: unit sun (ECEF); w: 1 if blades get the sun | `col(f.sun)` lib.rs:622 | x 10 y 10 z 10 ; **free: w** |
| `sun_w` | rgb: terrain's direct weight S (sun_intensity x tint) | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], 1.0]` lib.rs:623 | x 9 y 9 z 9 ; **free: w** |
| `sky_w` | rgb: terrain's sky weight K | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0]` lib.rs:624 | x 8 y 8 z 8 ; **free: w** |
| `seed` | placement layer seed state (ObjectKey, 5 words) | `ls.state` lib.rs:625 | x 1 y 1 z 1 w 1 |
| `lod` | (explicit full radius R0, explicit end R1, cell edge m, grid spacing m) | `[s.opts.r0, s.opts.r1, cell_m as f32, (GRID_UNITS as f64 * cell_m / 64.0) as f32]` lib.rs:626 | x 2 y 4 z 2 ; **free: w** |
| `grid` | (texels per side, finest units per texel, first texel dI, first texel dJ) | `[GRID as i32, GRID_UNITS as i32, grid0, grid0]` lib.rs:627 | x 4 y 5 z 2 w 2 |
| `eco` | near ecology window: (texels, finest units per texel log2, first dI, first dJ) | `[ECO as i32, ECO_NEAR_SHIFT as i32, eco_origin(ECO_NEAR_SHIFT, a.i0), eco_origin(ECO_NEAR_SHIFT, a.j` lib.rs:628 | x 4 y 3 z 3 w 3 |
| `eco_far` | far ecology window: same layout | `[ECO as i32, ECO_FAR_SHIFT as i32, eco_origin(ECO_FAR_SHIFT, a.i0), eco_origin(ECO_FAR_SHIFT, a.j0)]` lib.rs:629 | x 1 y 1 z 1 w 1 |
| `cell0` | (face, anchor cell i at level 26, anchor cell j, layer id of the class) | `[a.face as u32, anchor_cell_i as u32, anchor_cell_j as u32, CLUMP_LAYER as u32]` lib.rs:630 | x 2 y 7 z 7 w 1 |
| `wind` | xy: growth lean; zw unused | `[0.6, -0.8, 0.0, 0.0]` lib.rs:631 | x 2 y 2 ; **free: zw** |
| `debug` | xy: debug and legacy AA, z: forest floor study, w: anchor altitude | `[if s.opts.debug_profiles { s.debug_mode.max(1.0) } else { 0.0 }, s.legacy_aa as u32 as f32, s.fores` lib.rs:632 | x 2 y 4 z 1 w 3 |
| `norm` | terrain-normal window: (texels, shift, first dI, first dJ) | `[NORM as i32, NORM_SHIFT as i32, ((nci << NORM_SHIFT) - a.i0 as i64) as i32, ((ncj << NORM_SHIFT) - ` lib.rs:633 | x 1 y 1 z 1 w 1 |
| `l2f` | anchor-local (east, north) metres -> finest units: row-major 2x2 | `{ let st = 1i64 << 16; let bt = basis.transpose(); let di = bt * stw_planet_shape::offset::rel_offse` lib.rs:634 | x 14 y 14 z 10 w 10 |
| `snow` | x: snow depth (m, ADR 0038); yzw unused | `[f.snow_depth_m.max(0.0), 0.0, 0.0, 0.0]` lib.rs:643 | x 26 ; **free: yzw** |
| `plant_snow` |  | `f.plant_snow` lib.rs:644 | x 3 y 1 z 1 w 3 |
| `bed` |  | `f.bed` lib.rs:645 | x 2 y 2 z 2 w 3 |
| `trail` |  | `trail` lib.rs:610 | x 1 y 1 z 1 w 2 |
| `roots` |  | `f.roots` lib.rs:647 | x 2 y 2 z 2 w 4 |
| `woodland_offset` |  |  | w 2 ; **free: xyz** |
| `woodland` |  | `f.woodland` lib.rs:648 | **free: xyzw** |
| `shelter` |  | `f.shelter` lib.rs:649 | x 1 y 1 z 1 w 1 |
| `wind_field` | layers/wind | `f.wind_field` lib.rs:650 | x 7 y 7 z 10 w 7 |

### `Clump` (layers/grass/shaders/grass.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `pos` | xyz: root, camera-relative ECEF; w: blade widen factor |  | x 36 y 36 z 35 w 15 |
| `info` | x: species \| (blades drawn << 8) \| (culms drawn << 16); y, z: seeds; w: f32 bits of height scale |  | x 13 y 15 z 10 w 7 |

### `Species` (layers/grass/shaders/grass.slang), written as `layers/grass/src/species.rs::SpeciesGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `green` | rgb: green leaf reflectance; w: green leaf transmittance (green channel scale) | `[s.green[0], s.green[1], s.green[2], s.green_t * LIVE_TRANS]` species.rs:148 | x 4 y 4 z 4 w 1 |
| `cured` | rgb: cured leaf reflectance; w: cured share of leaves (late June) | `[s.cured[0], s.cured[1], s.cured[2], s.cured_share + (1.0 - s.cured_share) * cured]` species.rs:149 | x 3 y 3 z 3 w 2 |
| `head` | rgb: seed head / culm reflectance; w: share of the late June green dried since | `[s.head[0], s.head[1], s.head[2], cured]` species.rs:150 | x 2 y 2 z 2 w 3 |
| `shape` | (leaf length m, culm length m, blade width m, basal radius m) | `[s.leaf_m, s.culm_m, s.width_m, s.base_r_m]` species.rs:151 | x 8 y 3 z 5 w 2 |
| `lean` | (lean min rad, lean max rad, tip droop factor, crown radius m) | `[s.lean[0], s.lean[1], s.droop, s.crown_r_m]` species.rs:152 | x 1 y 1 z 1 w 2 |
| `count` | (leaves per clump, culms per clump, involute, seed head type) | `[s.leaves, s.culms, s.involute as u32, s.head_type]` species.rs:153 | x 2 y 2 z 1 w 1 |

### `Profile` (layers/grass/shaders/grass.slang), written as `layers/grass/src/species.rs::ProfileGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `cum` | cumulative species weights in 1/65536 for 4 slots (x..w) | `cum` species.rs:218 | x 1 y 1 z 1 ; **free: w** |
| `ids` | species ids of the 4 slots | `ids` species.rs:218 | x 2 y 2 z 2 w 2 |
| `t24` | survival threshold (24-bit) of the profile, 0, 0, 0 | `[p24, (round >= 0.5) as u32, 0, 0]` species.rs:220 | x 1 y 1 ; **free: zw** |
| `ground` | rgb: interspace ground reflectance; w: clump density per m^2 | `[p.ground[0], p.ground[1], p.ground[2], p.density]` species.rs:221 | x 1 y 1 z 1 w 1 |
| `canopy` | rgb: mean visible clump reflectance; w: clump fill (porosity factor) | `[refl[0] / wsum, refl[1] / wsum, refl[2] / wsum, p.fill]` species.rs:222 | x 1 y 1 z 1 w 1 |
| `geom` | (mean crown radius m, mean height m, mean transmittance, 0) | `[r, h / wsum, t, lean]` species.rs:223 | x 1 y 1 z 1 w 1 |
| `cure` | rgb: d(canopy reflectance) / d(cured share of leaves); w: share of the late June green dried since | `[cure[0] / wsum, cure[1] / wsum, cure[2] / wsum, cured]` species.rs:224 | x 2 y 2 z 2 w 1 |

### `Clump` (layers/grass/shaders/order.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `pos` | xyz: camera-relative root (m) |  | x 2 y 2 z 2 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `info` |  |  | x 3 ; unread here: yzw (a field of this name is read elsewhere in the folder) |

### `HzJob` (layers/lighting-gi/shaders/horizon.slang), written as `layers/lighting-gi/src/horizon_gpu.rs::HzJob`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `page` | (level, face, pi, pj) | `[f.id.level as u32, f.id.face as u32, f.id.pi, f.id.pj]` horizon_gpu.rs:73 | x 2 y 2 z 4 w 4 |
| `geo` | (cell_m, 1/M, 1/N, 0): mean cell edge, inverse radii of curvature | `[f.cell_m as f32, (1.0 / m) as f32, (1.0 / nn) as f32, 0.0]` horizon_gpu.rs:74 | x 2 y 1 z 1 ; **free: w** |
| `out` | (output page slot, first sector pair, sector pairs, 0) | `[out_slot, 0, TEXEL_WORDS as u32, 0]` horizon_gpu.rs:75<br>`[1] = first` horizon_gpu.rs:48<br>`[2] = pairs` horizon_gpu.rs:49 | x 1 y 2 z 2 ; **free: w** |
| `sectors` | per sector: (lattice direction i, j, metres per cell along it, 1 / Euler radius) | `std::array::from_fn(\|k\| { let g = sector_geo(f, k); [g.delta.x as f32, g.delta.y as f32, g.m_c as ` horizon_gpu.rs:76 | x 1 y 1 z 1 w 1 |

### `HzParams` (layers/lighting-gi/shaders/horizon.slang), written as `layers/lighting-gi/src/horizon_gpu.rs::HzParams`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `counts` | (jobs, items, hash mask, mode: 0 = whole pages, 1 = item list) | `[jobs, items, self.table_len - 1, mode]` horizon_gpu.rs:290 | y 1 z 3 w 1 ; unread here: x (a field of this name is read elsewhere in the folder) |
| `kp` | (band K, fine_step, step_cells, r_h cells) | `[kp.band as f32, kp.fine_step as f32, kp.step_cells as f32, R_H_CELLS as f32]` horizon_gpu.rs:291 | x 2 y 1 z 1 w 2 |
| `kp2` | (gc_from_m, max_dist_m, refraction k / (2 R0), fine_step^2 / r_h) | `[kp.gc_from_m as f32, MAX_DIST_M as f32, (REFRACTION_K / (2.0 * R0)) as f32, (kp.fine_step * kp.fine` horizon_gpu.rs:292 | x 3 y 2 z 3 w 1 |
| `slice` | x, y: march levels n0 .. n1 of this dispatch (y = 0: all); levels below n0 come from the stored words (a page job over several frames, lighting-gi-0010) | `[levels[0], levels[1], 0, 0]` horizon_gpu.rs:293 | x 1 y 2 ; **free: zw** |
| `kp3` | (near cells N (0: no sweep), step at N, sqrt-growth beta, line spacing (cells)) | `[kp.near_cells as f32, kp.step_at(kp.near_cells) as f32, beta as f32, kp.line_spacing as f32]` horizon_gpu.rs:294 | x 2 y 1 z 1 w 1 |
| `misc` | (sweep_min_level, samples per coarse segment, strip index offset, samples in [N, K]) | `[ if kp.near_cells > 0.0 { kp.sweep_min_level as u32 } else { u32::MAX }, sweep_per_segment(kp) as u` horizon_gpu.rs:295 | x 1 y 1 z 1 w 1 |

### `LocalUniform` (layers/lighting-gi/shaders/local_light.slang), written as `layers/lighting-gi/src/local.rs::LocalUniform`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `sky` | rgb: mean sky radiance in color.hdr units; w: 1 on, 0 off | `ratio.map(\|r\| (a * r) as f32)` engine.rs:125<br>`sky` engine.rs:1434<br>`= [k[0] * light.sky[0], k[1] * light.sky[1], k[2] * light.sky[2], on as u32 as f32]` engine.rs:2202 | x 2 y 2 z 2 w 2 |
| `camera` | xyz: camera ECEF, for the local up; w: rad per pixel | `= [rp.camera[0], rp.camera[1], rp.camera[2], (2.0 * (cam.fov_y * 0.5).tan() / self.height as f64) as` engine.rs:2203 | x 1 y 1 z 1 w 2 |
| `radius` | x: radius per metre of distance, y: min m, z: max m, w: max px | `[0] = *x, 2 => lu.thick[1] = *x, 3 => lu.thick[0] = *x, _ => lu.size[3] = *x as u32, } } lu.inv_view` engine.rs:2195<br>`[0.12, 0.25, 6.0, 160.0]` local.rs:33 | x 1 y 1 z 1 w 1 |
| `thick` | x: ground m, y: plant m, z: per metre of distance, w: strength of the bounce | `[3] = *x, 1 => lu.radius[0] = *x, 2 => lu.thick[1] = *x, 3 => lu.thick[0] = *x, _ => lu.size[3] = *x` engine.rs:2194<br>`[0.25, 0.012, 0.002, 1.0]` local.rs:33 | x 1 y 2 z 1 w 1 |
| `size` | xy: render size, z: frame, w: steps per side | `[3] = *x as u32, } } lu.inv_view_proj = rp.inv_view_proj` engine.rs:2198<br>`[w, h, frame, 6]` local.rs:33<br>`std::mem::size_of::<LocalUniform>() as u64` local.rs:93 | x 4 y 4 z 1 w 1 |

### `CullUniform` (layers/lighting-gi/shaders/sun_cascade.slang), written as `layers/lighting-gi/src/sun.rs::CullUniform`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `counts` | x: candidates, y: regions, z: list capacity per region, w: 0 | `[f.caster_count, plan.draws.len() as u32, planner.desc.max_casters_per_region, 0]` sun.rs:1360 | x 1 y 1 z 3 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `excluded` | xy: bitmask of layer ids 0..63 never drawn into a cascade | `[planner.desc.excluded_layers as u32, (planner.desc.excluded_layers >> 32) as u32, 0, 0]` sun.rs:1361 | x 1 y 1 ; **free: zw** |

### `Piece` (layers/lighting-gi/shaders/sun_cascade.slang), written as `layers/lighting-gi/src/sun.rs::PieceGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `shift` | xy: physical = window + shift; z: 1 / N; w: 0 |  | x 1 y 1 z 2 ; **free: w** |
| `region` | x: region index |  | x 1 ; **free: yzw** |

### `SunUniform` (layers/lighting-gi/shaders/sun_vis.slang), written as `layers/lighting-gi/src/sun.rs::SunUniform`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `sun` | xyz: unit, towards the key body; w: angular radius, rad | `[sun_rel.x, sun_rel.y, sun_rel.z, radius as f32]` sun.rs:1422 | x 5 y 5 z 5 w 6 |
| `view` | x: rad per pixel, y: contact max m, z: contact max px, w: tan(radius) | `[rad_per_px, p.contact_max_m, p.contact_max_px, radius.tan() as f32]` sun.rs:1423 | x 2 y 1 z 1 w 4 |
| `size` | xy: render size, z: mode (0 Live, 1 HistoryFree), w: frame | `[self.width, self.height, mode, f.frame_index]` sun.rs:1424 | x 6 y 5 z 3 w 4 |
| `counts` | x: pcf taps, y: blocker taps, z: contact steps, w: horizon descriptors | `[npcf, nblk, taps[2], nh as u32]` sun.rs:1425 | x 5 y 1 z 1 w 1 |
| `flags` | x: cascades, y: normals from vis.buffer, z: cloud map, w: debug term | `[self.planner.is_some() as u32, self.planner.is_some() as u32, f.cloud.is_some() as u32, f.debug as ` sun.rs:1426 | x 1 y 1 z 1 w 1 |
| `bias` | x: normal offset texels, y: depth bias texels, z: max kernel texels, w: blocker search distance m | `[p.normal_offset_texels, p.depth_bias_texels, p.max_kernel_texels, p.blocker_search_m]` sun.rs:1427 | x 1 y 1 z 3 w 1 |
| `contact` | x: min thickness m, y: thickness per metre of march, z: start offset px, w: depth eps px | `[p.contact_min_thickness_m, p.contact_thickness_per_m, p.contact_start_px, p.contact_eps_px]` sun.rs:1428 | x 1 y 1 z 1 w 1 |
| `contact2` | x: thickness in pixel footprints, y: rays over the disc (HistoryFree), z: pixels per step | `[p.contact_thickness_px, taps[3].max(1) as f32, p.contact_step_px, 0.0]` sun.rs:1429 | x 1 y 1 z 1 ; **free: w** |
| `cloud_u` | cloud map coordinates: u = dot(p, xyz) + w | `cloud_u` sun.rs:1420 | x 1 y 1 z 1 w 1 |
| `cloud_v` |  | `cloud_v` sun.rs:1420 | x 1 y 1 z 1 w 1 |
| `taps` | [0, 48): PCF disc, [48, 64): blocker disc; xy unit disc, z weight | `tap_arr` sun.rs:1433 | x 4 y 4 z 2 w 2 |
| `disc` | 64 entries of the limb-darkened disc fraction at y = -1 + 2 i / 63 | `disc` sun.rs:1420 | x 2 y 2 z 2 w 2 |
| `layer_state` |  | `crate::samples::layer_seed(self.world_seed).state` sun.rs:1435 | x 3 y 3 z 3 w 3 |
| `march` | near terrain: x: hash mask of the data pool, y: steps, z: max levels below the page level, w: on | `[ self.height_pool.as_ref().map_or(0, \|h\| h.mask), p.near_steps, p.near_max_levels, (self.height_p` sun.rs:1436 | x 1 y 2 z 1 w 3 |
| `march2` | x: data cell >= x * footprint, y: range in page texels (r_h), z: first step in data cells, w: and in footprints | `[p.near_footprint, p.near_range_texels, p.near_start_cells, p.near_start_footprints]` sun.rs:1442 | x 1 y 1 z 1 w 1 |
| `sky` | x: write light.sky_vis from the horizons, y: near-terrain steps per sky azimuth (0: far only) | `[p.sky_from_horizon as u32, p.sky_near_steps, 0, 0]` sun.rs:1443 | x 2 y 4 ; unread here: zw (a field of this name is read elsewhere in the folder) |

### `HorizonDesc` (layers/lighting-gi/shaders/sun_vis.slang), written as `layers/lighting-gi/src/sun.rs::HorizonDescGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `origin` | xyz: corner of texel (0, 0) relative to the camera, w: 1 / texel | `[0, 0]` sun.rs:394<br>`v4(h.origin - f.camera, (1.0 / h.texel_m) as f32)` sun.rs:1375<br>`= s.origin_for(camera, n)` sun.rs:395 | x 2 y 2 z 2 w 2 |
| `axis_u` | xyz: unit, w: texel m | `v4(h.axis_u, h.texel_m as f32)` sun.rs:1376 | x 2 y 2 z 2 w 3 |
| `axis_v` | xyz: unit, w: texels per side | `v4(h.axis_v, h.side as f32)` sun.rs:1377 | x 2 y 2 z 2 w 3 |
| `up` | xyz: geodetic up at the origin, w: 1 / Earth radius | `v4(h.up, h.curvature as f32)` sun.rs:1378 | x 1 y 1 z 1 w 1 |
| `north` | xyz: geodetic north at the origin, w: fade against the next coarser page (lighting-gi-0010) | `v4(h.north, h.fade)` sun.rs:1379 | x 2 y 2 z 2 w 2 |
| `slot` | x: page slot in light.horizon_pages, y: level \| face << 8 \| near-from-coarser << 16, z, w: page pi, pj | `h.page.map_or([h.slot, (h.near_from_coarser as u32) << 16, 0, 0], \|g\| { [h.slot, g.level as u32 \|` sun.rs:1380 | x 13 y 10 z 7 w 7 |

### `MatFrame` (layers/materials/shaders/materials.slang), written as `layers/materials/src/lib.rs::MatFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `cam` | xyz: camera lattice point (units of 2^-8 m), w: octave count | `= [ip[0], ip[1], ip[2], self.material.octaves.len() as i32]` lib.rs:968<br>`= [cam.p[0], cam.p[1], cam.p[2], material.octaves.len() as i32]` lib.rs:1144 | x 1 y 1 z 1 w 1 |
| `cam_sub` | xyz: camera sub-unit offset [0, 1), w: pixel angle (rad) | `= [sub[0] as f32, sub[1] as f32, sub[2] as f32, pix as f32]` lib.rs:969<br>`= [cam.sub[0], cam.sub[1], cam.sub[2], 0.0]` lib.rs:1145 | x 1 y 1 z 1 w 2 |
| `lod` | xyz: LOD camera minus camera (m), w: 1 = read terrain_micro | `= [lod.x as f32, lod.y as f32, lod.z as f32, self.shared.micro as u32 as f32]` lib.rs:970 | x 1 y 1 z 1 w 1 |
| `relief` | x, y: relief fade-out ratio (cell / footprint) start, end; z: base roughness; w: debug bits (1 no relief, 2 no albedo) | `= [self.material.relief_out.0, self.material.relief_out.1, self.material.base_rough, dbg as f32]` lib.rs:973<br>`= [material.relief_out.0, material.relief_out.1, material.base_rough, 0.0]` lib.rs:1146 | x 1 y 1 z 2 w 1 |
| `dims` | x, y: size; z: w of octave 0; w: mode PVT (mode 1): plane of the cache region and the camera's place on it | `= [self.shared.width, self.shared.height, W_MIN, if self.mode == Mode::Pvt { 1 } else { 0 }]` lib.rs:974<br>`= [0, 0, W_MIN, 0]` lib.rs:1147 | x 4 y 4 z 1 w 1 |
| `east` | xyz: plane east (ECEF), w: finest texel size t0 (m) | `= [e.x as f32, e.y as f32, e.z as f32, cfg.t0 as f32]` lib.rs:1002 | x 2 y 2 z 2 w 3 |
| `north` | xyz: plane north (ECEF), w: levels | `= [n.x as f32, n.y as f32, n.z as f32, cfg.levels as f32]` lib.rs:1003 | x 2 y 2 z 2 w 1 |
| `cam_plane` | z: camera height above the region plane (m); xyw: unused | `= [0.0, 0.0, local.z as f32, 0.0]` lib.rs:1004 | **free: xyzw** |
| `pvt` | x: window (pages per side), y: page texels, z: atlas pages per row, w: feedback on | `= [cfg.window as i32, cfg.page as i32, cfg.per_row() as i32, 1]` lib.rs:1005 | x 2 y 3 z 2 w 1 |
| `lvl_page` | per level: xy camera texel index (integer), zw: window origin page (integer) | `[l] = [ci[0] as i32, ci[1] as i32, o[0] as i32, o[1] as i32]` lib.rs:1013 | x 1 y 1 z 1 w 1 |
| `lvl_frac` | per level: xy camera texel fraction, zw: unused standing steppe (include/steppe.slang): the cube-face lattice linearised at the camera | `[l] = [(c[0] - ci[0]) as f32, (c[1] - ci[1]) as f32, 0.0, 0.0]` lib.rs:1014 | x 1 y 1 ; **free: zw** |
| `steppe_ij` | xy: finest units (integer), z: face, w: 1 = on | `= [c.x.floor() as u32, c.y.floor() as u32, face as u32, on]` lib.rs:560 | x 7 y 7 w 1 ; **free: z** |
| `steppe_ri` | xyz: finest units of I per metre (ECEF), w: camera's fraction | `= v4(east * de.x + north * dn.x, c.x.fract())` lib.rs:561 | x 2 y 2 z 2 w 2 |
| `steppe_rj` |  | `= v4(east * de.y + north * dn.y, c.y.fract())` lib.rs:562 | x 2 y 2 z 2 w 2 |
| `steppe_ei` | xyz: metres per unit of I (ECEF), w: metres per unit (mean edge) | `= v4(ei, 0.5 * (ei.length() + ej.length()))` lib.rs:564 | x 3 y 3 z 3 w 4 |
| `steppe_ej` |  | `= v4(ej, -1e7)` lib.rs:565<br>`[3] = h as f32` lib.rs:981 | x 1 y 1 z 1 w 3 |
| `steppe_up` | xyz: up at the camera, w: distance where the steppe starts (m) | `= v4(up, near.0 as f64)` lib.rs:566 | x 8 y 8 z 8 w 1 |
| `steppe_sun` | xyz: direction to the sun, w: distance where it is complete | `= v4(sun, near.1 as f64)` lib.rs:567 | x 1 y 1 z 1 w 1 |
| `steppe_cover` | xy: camera in land-cover texels, zw: 1 / size (0: no map) | `= [u[0] as f32, u[1] as f32, 1.0 / l.size[0] as f32, 1.0 / l.size[1] as f32]` lib.rs:570 | x 1 y 1 z 2 w 1 |
| `steppe_sage` | xy: distances over which sagebrush fades in (m) | `= [self.sage_near.get().0, self.sage_near.get().1, 0.0, 0.0]` lib.rs:976 | x 3 y 2 ; **free: zw** |

### `Oct` (layers/materials/shaders/materials.slang), written as `layers/materials/src/lib.rs::GpuOct`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `amp` | x: albedo amplitude, y: warm amplitude, z: relief height per cell size, w: relief slope rms | `[o.albedo_std / self.noise_std, o.warm_std / self.noise_std, o.slope_rms / self.grad_rms_t, o.slope_` lib.rs:171 | x 1 y 1 z 1 w 4 |
| `sa` | albedo stream seed (xyz), w: octave w | `[sa.s[0], sa.s[1], sa.s[2], o.w]` lib.rs:172 | x 1 y 1 z 1 w 2 |
| `oa` | albedo stream lattice offset (xyz) | `[sa.off.0[0], sa.off.0[1], sa.off.0[2], 0]` lib.rs:173 | x 1 y 1 z 1 w 1 |
| `sr` | relief stream seed (xyz) | `[sr.s[0], sr.s[1], sr.s[2], 0]` lib.rs:174 | x 5 y 5 z 5 w 5 |
| `orl` | relief stream lattice offset (xyz) | `[sr.off.0[0], sr.off.0[1], sr.off.0[2], 0]` lib.rs:175 | x 5 y 5 z 5 w 5 |

### `Frame` (layers/micro-plant/shaders/micro_plant.slang), written as `layers/micro-plant/src/lib.rs::FrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `axes` | along, across, normal (ECEF); w: camera there (um) | `[ax(st.t), ax(across), ax(st.n)]` lib.rs:235 | x 9 y 9 z 9 w 3 |
| `s0` | whole um along the blade at the origin, seed | `[whole as i32, b.seed as i32, 0, 0]` lib.rs:236 | x 3 y 1 ; **free: zw** |
| `shape` | fraction of a um, curvature (1/um), length, half width (um) | `[(foot_um - whole) as f32, (BEND / (LEN_M * 1e6)) as f32, (LEN_M * 1e6) as f32, HALF_WIDTH_UM as f32` lib.rs:237 | x 1 y 2 z 3 w 1 |
| `sun` |  | `[f.sun.x as f32, f.sun.y as f32, f.sun.z as f32, f.cam.viewport.x as f32]` lib.rs:238 | x 3 y 3 z 3 w 1 |
| `up` |  | `off.basis.z_axis` lib.rs:63<br>`[b.up.x as f32, b.up.y as f32, b.up.z as f32, f.cam.viewport.y as f32]` lib.rs:239 | x 3 y 3 z 3 w 1 |
| `sun_w` |  | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], (2.0 * (f.cam.fov_y * 0.5).tan() / f.cam.viewport.y as f64) as ` lib.rs:240 | x 2 y 2 z 2 w 1 |
| `sky_w` |  | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0]` lib.rs:241 | x 3 y 3 z 3 ; **free: w** |

### `TaaParams` (layers/render-core/shaders/taau.slang), written as `layers/render-core/src/taau.rs::TaauParams`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `delta` | xyz: camera position this frame minus last frame (m), w: weight at speed | `[delta.x as f32, delta.y as f32, delta.z as f32, self.taa_tune[1]]` engine.rs:2486 | x 1 y 1 z 1 w 1 |
| `params` | x: blend weight of the current frame, y: 1 resets the history, zw: size | `params` engine.rs:1434<br>`[self.taa_tune[0], reset, self.width as f32, self.height as f32]` engine.rs:2487<br>`= AtmosphereParams { scattering_band, ..AtmosphereParams::natural_present_slc().with_aod550(aod550) ` engine.rs:899 | x 1 y 1 z 1 w 1 |
| `tune` | x: clip box half-width in sigma, y: speed (px/frame) of full weight, z: 1 uses vis.motion, w: pre-exposure now / last frame | `[ self.taa_tune[2], self.taa_tune[3], if std::env::var("STW_TAA_MOTION").as_deref() == Ok("0") { 0.0` engine.rs:2488 | x 1 y 1 z 1 w 2 |
| `rest` | x: clip half-width near rest, in sigma of the history's own spread (0: off), y: speed (px/frame) where rest ends | `[self.taa_rest[0], self.taa_rest[1], 0.0, 0.0]` engine.rs:2494 | x 2 y 1 ; **free: zw** |

### `Frame` (layers/shrubs/shaders/near.slang), written as `layers/shrubs/src/near.rs::NearFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `sun` | direction (ECEF); w radians per pixel | `v(f.sun_dir, f.px_angle as f32)` near.rs:488 | x 4 y 4 z 4 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `sun_w` | w day of year + the camera's elevation (m) / 10000 | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], f.doy + (h as f32).clamp(0.0, 9000.0) * 1e-4]` near.rs:489 | x 3 y 3 z 3 w 5 |
| `sky_w` | w 1: drawing the trees' sun depth map, 2: their fine one | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0]` near.rs:490<br>`[3] = 1.0` near.rs:497<br>`[3] = 2.0` near.rs:500 | x 1 y 1 z 1 w 3 |
| `wind_field` | layers/wind | `f.wind_field` near.rs:491 | x 3 y 3 z 3 w 1 |

### `ShrubFrame` (layers/shrubs/shaders/shrubs.slang), written as `layers/shrubs/src/pass.rs::ShrubFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `camera` | xyz camera ECEF (f32), w radians per pixel | `= [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32]` pass.rs:206 | x 1 y 1 z 1 w 1 |
| `cam_units` | camera ECEF in 2^-8 m units, integer part | `= [fl.x as i32, fl.y as i32, fl.z as i32, 0]` pass.rs:209 | x 2 y 2 z 2 ; **free: w** |
| `cam_frac` | xyz fractional units; w number of octaves | `= [fr.x as f32, fr.y as f32, fr.z as f32, self.octaves.len().min(MAX_OCT) as f32]` pass.rs:211 | x 2 y 2 z 2 w 1 |
| `sun` | xyz direction to the sun; w 1 applies light.sun_vis | `= [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, f.sun_vis as u32 as f32]` pass.rs:212 | x 1 y 1 z 1 w 1 |
| `sun_w` | rgb terrain's direct weight S; w SPAN px | `= [f.sun_w[0], f.sun_w[1], f.sun_w[2], NORMAL_SPAN_PX]` pass.rs:213 | x 10 y 10 z 10 w 1 |
| `sky_w` | rgb terrain's sky weight K; w light.sky_vis 0 off, 1 on, 2 with bounce | `= [f.sky_w[0], f.sky_w[1], f.sky_w[2], if f.sky_vis { if f.sky_bounce { 2.0 } else { 1.0 } } else { ` pass.rs:214 | x 6 y 6 z 6 w 2 |
| `grid` | cover grid: face, ci0, cj0, ni | `= self.grid` pass.rs:215 | x 1 y 1 z 1 w 2 |
| `grid2` | x nj, y debug mode, z 1 canopy directional term | `= [self.grid_nj, self.debug, (std::env::var("STW_SHRUBS_DIR").as_deref() != Ok("0")) as u32, f.near_` pass.rs:217 | x 1 y 2 z 1 w 2 |
| `crown` | x cell (m), y log2 cell in 2^-8 m units, z, w crown radius (px) fade-in | `= [CROWN_CELL_M, (CROWN_CELL_M * 256.0).log2().floor(), px[0], px[1]]` pass.rs:223 | x 3 y 1 z 1 w 1 |
| `crown_seed` |  | `= [self.crown_seed[0], self.crown_seed[1], self.crown_seed[2], 0]` pass.rs:224 | x 3 y 3 z 3 ; **free: w** |
| `clump` | x edge half width, y 1 / RMS of gnoise3, z thicket inside cover, w crown radius (cells) at z | `= [EDGE_HALF_WIDTH, 1.0 / GNOISE3_RMS, THICKET_COVER_IN, crown_radius_cells(THICKET_COVER_IN)]` pass.rs:226 | x 4 y 2 z 1 ; **free: w** |
| `topo` | x concavity weight (per m), y aspect weight, z concavity spacing (m), w 1 = draw nothing (A/B) | `= [env("STW_SHRUBS_CONC").unwrap_or(TOPO_CONCAVITY), env("STW_SHRUBS_ASPECT").unwrap_or(TOPO_ASPECT)` pass.rs:227 | x 1 y 1 z 4 w 1 |
| `limits` | gap ratio min, max; cured share of the grass; free | `= [GAP_RATIO[0], GAP_RATIO[1], f.grass_cured, 0.0]` pass.rs:228 | x 1 y 1 z 1 ; **free: w** |
| `rock` | x 1 reads geology.rock, y snow depth, zw unused | `[1] = f.snow_depth_m` pass.rs:203<br>`[0] = 1.0` pass.rs:231 | x 1 y 4 ; **free: zw** |
| `plant_snow` |  | `= f.plant_snow` pass.rs:199 | x 1 y 2 z 2 w 1 |
| `season` | x day of year | `= [f.doy, 0.0, 0.0, 0.0]` pass.rs:200 | x 2 ; **free: yzw** |
| `rock_ends` |  | `= e` pass.rs:230 | x 1 y 1 z 1 w 1 |
| `oct` |  | `[i] = [sd.s[0], sd.s[1], sd.s[2], *w]` pass.rs:234 | x 4 y 4 z 4 w 2 |
| `off` |  | `[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], amp.to_bits()]` pass.rs:235 | x 4 y 4 z 4 w 1 |
| `shelter` |  | `= f.shelter` pass.rs:201 | x 1 y 1 z 1 w 1 |
| `wind_field` | layers/wind | `= f.wind_field` pass.rs:202 | x 3 y 3 z 3 w 1 |

### `SnowFrame` (layers/snow-ice/shaders/snow.slang), written as `layers/snow-ice/src/pass.rs::SnowFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `camera` | xyz: camera ECEF (f32, lat/lon only); w: radians per pixel | `= [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32]` pass.rs:412 | x 1 y 1 z 1 w 2 |
| `cam_units` | camera ECEF in 2^-8 m units, integer part | `= [fl.x as i32, fl.y as i32, fl.z as i32, 0]` pass.rs:415 | x 2 y 2 z 2 ; **free: w** |
| `cam_frac` | xyz: fractional units of the camera; w: detail on (1) | `= [fr.x as f32, fr.y as f32, fr.z as f32, f.detail as u32 as f32]` pass.rs:417 | x 2 y 2 z 2 w 3 |
| `sun` | xyz: unit direction to the sun | `= [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, 0.0]` pass.rs:418 | x 6 y 6 z 6 ; **free: w** |
| `sun_w` | rgb: terrain's direct weight S | `= [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0]` pass.rs:419 | x 3 y 3 z 3 ; **free: w** |
| `sky_w` | rgb: terrain's sky weight K | `= [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0]` pass.rs:420 | x 1 y 1 z 1 ; **free: w** |
| `region` | north edge lat, west edge lon (deg), cells per deg, edge blend (deg) | `= [n as f32, w as f32, (1.0 / self.field.res_deg) as f32, EDGE_DEG]` pass.rs:422 | x 2 y 2 z 2 w 1 |
| `region_size` | width, height (cells), south edge lat, east edge lon | `= [self.field.width as f32, self.field.height as f32, s as f32, e as f32]` pass.rs:423 | x 1 y 1 z 1 w 1 |
| `global_` | north edge lat, west edge lon, cells per deg, south edge lat |  | x 1 y 1 z 2 w 1 |
| `alb_fresh` | rgb: fresh snow albedo; w: age scale tau (days) | `= [ALBEDO_FRESH[0], ALBEDO_FRESH[1], ALBEDO_FRESH[2], AGE_TAU_DAYS]` pass.rs:425 | x 1 y 1 z 1 w 1 |
| `alb_aged` | rgb: albedo at F_age = 1; w: noise normalisation 1 / RMS | `= [ALBEDO_AGED[0], ALBEDO_AGED[1], ALBEDO_AGED[2], 1.0 / GNOISE3_RMS]` pass.rs:426 | x 1 y 1 z 1 w 1 |
| `shape` | x: threshold half width, y: shed share at full steepness, z: cos slope start, w: cos slope full | `= [THRESHOLD_HALF_WIDTH, SHED, SLOPE_START_DEG.to_radians().cos(), SLOPE_FULL_DEG.to_radians().cos()` pass.rs:427 | x 2 y 1 z 2 w 1 |
| `misc` | x: SPAN px, y: region cell (m), z: global cell (m), w: number of octaves | `= [NORMAL_SPAN_PX, cell_m, 0.05 * 111_195.0, o.w.len().min(MAX_OCT) as f32]` pass.rs:430 | x 1 y 1 z 1 w 2 |
| `oct` | per octave: (seed s.xyz, w) | `[i] = [sd.s[0], sd.s[1], sd.s[2], o.w[i]]` pass.rs:433 | x 5 y 5 z 5 w 3 |
| `off` | per octave: (offset xyz, amplitude as float bits) | `[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], o.amp[i].to_bits()]` pass.rs:434 | x 5 y 5 z 5 w 2 |
| `relief` | x: relief amplitude a at 1 m (m), y: exponent H, z: coarsest octave w used, w: interception days | `= [RELIEF_A_M * k, RELIEF_H, RELIEF_W_MAX as f32, INTERCEPT_DAYS]` pass.rs:438 | x 3 y 1 z 1 w 2 |
| `relief_off` | xyz: lattice offset of the relief noise (2^-8 m units) | `= RELIEF_LATTICE_OFFSET` pass.rs:439 | x 1 y 1 z 1 ; **free: w** |
| `egrid` | grass.emergent: x 1 on, y cell (m), z cells per side, w tail length over height (TAIL_K) | `= [1.0, EMERGENT_CELL_M, EMERGENT_N as f32, TAIL_K]` pass.rs:453 | x 2 y 1 z 1 w 1 |
| `e_anchor` | xyz: grass's anchor minus camera (ECEF, m); w: tail cap (m) | `= [e.anchor_rel[0], e.anchor_rel[1], e.anchor_rel[2], TAIL_MAX_M]` pass.rs:454 | x 2 y 2 z 2 w 1 |
| `e_basis_e` | xyz: anchor east (ECEF); w: tail peak depth over height | `= [e.basis_e[0], e.basis_e[1], e.basis_e[2], TAIL_DEPTH]` pass.rs:455 | x 4 y 4 z 4 w 1 |
| `e_basis_n` | xyz: anchor north (ECEF); w: mound depth over height | `= [e.basis_n[0], e.basis_n[1], e.basis_n[2], MOUND_DEPTH]` pass.rs:456 | x 4 y 4 z 4 w 1 |
| `wind` | xy: storm drift wind 1, downwind (east, north); z: its share; w: wind 2's share | `= [ae, an, a.1, b.1]` pass.rs:457 | x 1 y 1 z 1 w 1 |
| `wind2` | xy: storm drift wind 2, downwind (east, north); z, w: drift fade distances (m) | `= [be, bn, 0.0, 0.0]` pass.rs:458<br>`[2] = DRIFT_FADE_M[0]` pass.rs:472<br>`[3] = DRIFT_FADE_M[1]` pass.rs:473 | x 1 y 1 z 1 w 1 |
| `drift` | drift map: x cells per side, y cell (m), z number of grid offsets | `= [DRIFT_N as f32, DRIFT_CELL_M, offs.len() as f32, 0.0]` pass.rs:464 | x 4 y 4 z 1 ; **free: w** |
| `domain` | unit storm centre and inverse chord radius | `= domain` pass.rs:397 | x 1 y 1 z 1 w 3 |
| `shaded` | depth (m), liquid saturation, age (days), recent drainage | `= q.shade` pass.rs:399 | x 1 y 1 z 1 w 1 |
| `sunny` |  | `= q.sunny` pass.rs:400 | x 1 y 1 z 1 w 1 |
| `plants` | canopy fraction, loading east/north wind m/s, thaw | `= [q.plants[0], q.loading_wind[0], q.loading_wind[1], q.plants[3]]` pass.rs:401 | x 1 y 1 z 1 ; **free: w** |
| `bed` |  | `= if depth > 0.001 && altitude < 7. { [row(east), row(north)] } else { [[0.` pass.rs:389<br>`= self.bed` pass.rs:405 | x 8 y 8 z 8 w 8 |
| `weather` |  | `= [depth, wet, travel, altitude as f32]` pass.rs:390<br>`= self.weather` pass.rs:406 | x 1 y 1 z 1 w 1 |
| `trackCount` |  |  | x 1 y 1 z 1 ; **free: w** |
| `steps` |  | `= self.tracks.nearby(c, axis(self.bed[0]), axis(self.bed[1]))` pass.rs:409 | x 2 y 2 z 2 w 2 |

### `MicroFrame` (layers/terrain-micro/shaders/micro.slang), written as `layers/terrain-micro/src/pass.rs::MicroFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `c2e` | rows: camera axes -> region ENU | `= id` pass.rs:219<br>`[k] = [r.x as f32, r.y as f32, r.z as f32, 0.0]` pass.rs:311 | x 3 y 3 z 3 ; **free: w** |
| `e2w` | rows: region ENU -> ECEF axes | `= id` pass.rs:220<br>`[k] = [reg.basis.col(0)[k] as f32, reg.basis.col(1)[k] as f32, reg.basis.col(2)[k] as f32, 0.0]` pass.rs:312 | x 6 y 6 z 6 ; **free: w** |
| `proj` | tan(fov_x / 2), tan(fov_y / 2), near (m), pixel angle (rad) | `= [(tany * w / h) as f32, tany as f32, cam.near as f32, (cam.fov_y / h) as f32]` pass.rs:316 | x 3 y 3 z 1 w 2 |
| `res` | w, h, 1 / w, 1 / h | `= [w as f32, h as f32, (1.0 / w) as f32, (1.0 / h) as f32]` pass.rs:317 | x 3 y 3 z 3 w 3 |
| `jit` | jitter x, y (px), mode (0 off, 1 on), shadows (0 / 1) | `= [o.jitter[0], o.jitter[1], if o.count { 2.0 } else { o.detail as u32 as f32 }, o.shadows as u32 as` pass.rs:318 | x 2 y 2 z 3 w 2 |
| `lod` | xyz: camera the octave weights are computed from, minus the camera (ENU, m) | `= [lod.x as f32, lod.y as f32, lod.z as f32, o.silhouette]` pass.rs:320 | x 1 y 1 z 1 w 1 |
| `sun` | xyz: direction to the sun (ENU) | `sun` engine.rs:2276<br>`= [s.x as f32, s.y as f32, s.z as f32, o.bisect_px]` pass.rs:322 | x 6 y 6 z 3 w 1 |
| `iflags` | n octaves, region seed, n lithologies, max march steps | `= [k.oct.len() as u32, seed, k.lith.len() as u32, MAX_STEPS]` pass.rs:221<br>`= [self.consts.oct.len() as u32, reg.seed, self.consts.lith.len() as u32, o.max_steps]` pass.rs:325 | x 3 y 2 z 2 w 1 |
| `misc` | log2 GEOM_PX (size in px at which a group starts to become geometry), trace (1: grid traversal, 0: fixed-step march), incidence floor of the LOD footprint, 0 | `= [(GEOM_PX as f32).log2(), 0.0, 1.0, 0.0]` pass.rs:222<br>`= [o.geom_px.log2(), o.trace as u32 as f32, o.inc_floor, 0.0]` pass.rs:323 | x 2 y 1 z 1 ; **free: w** |
| `shd` | shadow march: step (x grain size), min shadow-casting grain size (px), max steps per octave, mode (0: fixed steps per pixel, 1: exact at quarter resolution, casters >= sh | `= [0.3, 0.0, 8.0, 0.0]` pass.rs:223<br>`= [o.shadow_step, o.shadow_px, o.shadow_steps as f32, o.shadow_quarter as u32 as f32]` pass.rs:324 | x 1 y 3 z 1 w 3 |
| `cam` | per octave: camera lattice cell xy, offset in the cell xy (f32 bits) | `&cam` engine.rs:2276<br>`[i] = [c.cell[0], c.cell[1], c.frac[0].to_bits() as i32, c.frac[1].to_bits() as i32]` pass.rs:225<br>`[i] = [c.cell[0], c.cell[1], c.frac[0].to_bits() as i32, c.frac[1].to_bits() as i32]` pass.rs:328 | x 2 y 2 z 2 w 2 |

### `Oct` (layers/terrain-micro/shaders/micro.slang), written as `layers/materials/src/lib.rs::GpuOct`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `a` | d, cell, occupancy per slot, h_ratio |  | x 17 y 10 z 10 w 10 |
| `b` | angular, pe, kind, slots |  | x 2 y 3 z 6 w 2 |
| `c` | elong min, elong max, bury min, bury max |  | x 3 y 3 z 3 w 3 |
| `x` | hmax (m), log2(d) of its group, log2 of its cross-fade factor, group index |  | x 123 y 120 z 120 w 124 |

### `TalusFrame` (layers/terrain-micro/shaders/talus.slang), written as `layers/terrain-micro/src/talus_pass.rs::TalusFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `sun` | direction, w intensity | `sun` talus_pass.rs:454 | x 1 y 1 z 1 w 1 |
| `sky` | rgb, w ambient | `f.sky` talus_pass.rs:454 | x 1 y 1 z 1 w 1 |
| `up` | vertical at the camera, w: pixel angle (rad) |  | x 2 y 2 z 2 w 1 |

### `TalusBlock` (layers/terrain-micro/shaders/talus.slang), written as `layers/terrain-micro/src/talus_pass.rs::GpuBlock`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `q` | axes as a quaternion | `glam::DQuat::from_mat3(&b.axes).as_quat().to_array()` talus_pass.rs:345 | x 2 y 2 z 2 w 2 |

### `TalusVertex` (layers/terrain-micro/shaders/talus.slang), written as `layers/terrain-micro/src/block_shape.rs::Vertex`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `p` |  | `p.extend(id).to_array()` block_shape.rs:326 | x 2 y 2 z 2 w 2 |
| `n` |  | `nn.extend(spall.max(1.0 - to_edge(q) / deep)).to_array()` block_shape.rs:326 | x 3 y 3 z 3 w 3 |

### `SelParams` (layers/terrain/shaders/select.slang), written as `layers/terrain/src/gpu_select.rs::SelParamsGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `planes` | frustum side planes in the cell basis: inside if dot(xyz, c) + w >= -r | `planes` gpu_select.rs:1277 | x 1 y 1 z 1 w 1 |
| `cam_e` | camera position (cell basis, from ECEF origin), w = dh (horizon distance to the occluder) | `[e.x as f32, e.y as f32, e.z as f32, view.dh as f32]` gpu_select.rs:1279 | x 2 y 2 z 2 w 1 |
| `basis` | cell basis columns in ECEF axes (instance offsets for the draw pass) | `[col(b.x_axis), col(b.y_axis), col(b.z_axis)]` gpu_select.rs:1280 | x 3 y 3 z 3 ; **free: w** |
| `p` | (px per rad, target px, h_ref of the face anchors, dh^2) | `[view.ppr as f32, params.target_px as f32, h_cam as f32, (view.dh * view.dh) as f32]` gpu_select.rs:1281 | x 4 y 3 z 4 w 1 |
| `q` | (max level, frame, page table mask, edit count) | `[cap, frame as u32, gs.pt.mask, gs.edits.len() as u32]` gpu_select.rs:1282 | x 5 y 10 z 1 w 1 |
| `l6a` | level-6 page slot of faces 0 .. 3 | `[l6[0], l6[1], l6[2], l6[3]]` gpu_select.rs:1283 | x 1 y 1 z 1 w 1 |
| `l6b` | faces 4, 5; z: configured max level (q.x is this frame's cap); w unused | `[l6[4], l6[5], params.max_level as u32, 0]` gpu_select.rs:1284 | x 1 y 1 z 2 w 1 |
| `caps` | (instance cap, request cap, page request cap, leaf cap) | `[gs.vertex_slots, REQ_CAP, PREQ_CAP, LEAF_CAP]` gpu_select.rs:1285 | x 1 y 1 z 1 w 1 |
| `ls` | terrain LayerSeed state (refinement noise, terrain-0019) | `t.ls.state` gpu_select.rs:1286 | x 1 y 1 z 1 w 1 |
| `ring` | (RING_M, k, g_min, preload splits): terrain-0020 ring radius around the eye, metres; geology-0014 incidence split | `{ let (k, g) = crate::select::incidence(); [ring_m(), k as f32, g as f32, preload_splits()] }` gpu_select.rs:1287 | x 1 y 2 z 1 w 1 |

### `LevelU` (layers/terrain/shaders/select.slang), written as `bench/src/standin.rs::Level`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `v` | (level, 0, 0, 0); one per 256-byte stride |  | x 1 ; **free: yzw** |

### `PageInfo` (layers/terrain/shaders/select.slang), written as `packed by hand`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `f` | (offset, scale, finest-unit length m, refinement pad m) |  | x 2 y 2 z 3 w 2 |
| `u` | (level, face, pi, pj) |  | x 2 y 1 z 2 w 2 |
| `m` | (child mask: bit (cj & 1) * 2 + (ci & 1) set if that level P + 1 page exists, 0, 0, 0) |  | x 11 y 10 z 10 w 1 |

### `Edit` (layers/terrain/shaders/select.slang), written as `layers/terrain/src/gpu_select.rs::Edit`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `h` | (kind, index, 0, 0): 0 child entry, 1 page table entry, 2 page record | `[1, h, 0, 0]` gpu_select.rs:352<br>`[1, h as u32, 0, 0]` gpu_select.rs:362<br>`[1, h as u32, 0, 0]` gpu_select.rs:383 | x 2 y 3 ; **free: zw** |
| `a` |  | `[k0, k1, slot, 0]` gpu_select.rs:352<br>`[TOMB, 0, 0, 0]` gpu_select.rs:362<br>`[e[0], e[1], e[2], 0]` gpu_select.rs:383 | x 3 y 2 z 2 w 2 |
| `b` |  | `[0; 4]` gpu_select.rs:352<br>`[0; 4]` gpu_select.rs:362<br>`[0; 4]` gpu_select.rs:383 | x 1 y 1 z 1 w 1 |
| `c` |  | `[0; 4]` gpu_select.rs:352<br>`[0; 4]` gpu_select.rs:362<br>`[0; 4]` gpu_select.rs:383 | x 1 y 1 z 1 w 1 |

### `GenJob` (layers/terrain/shaders/terrain.slang), written as `layers/terrain/src/gpu.rs::GenJob`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `page_base` | (vertex 0 column, row in level-V units from the page sample origin, s = V - P, page slot) | `[base(i0, pk.pi, sv), base(j0, pk.pj, sv), sv as i32, pslot as i32]` gpu.rs:702 | x 1 y 1 z 1 w 1 |
| `page_q` | (offset - h_ref, scale, finest-unit length m, slope filter) | `[(page.dir.offset as f64 - s.h_ref) as f32, page.dir.scale, page_finest_m(pk) as f32, crate::height:` gpu.rs:703 | x 1 y 1 z 1 w 1 |
| `lattice` | (face, I of vertex 0, J of vertex 0, V) | `[face as u32, i0 as u32, j0 as u32, v]` gpu.rs:704 | x 2 y 2 z 2 w 2 |
| `info` | (output slot, P, normal tile (terrain-0026; NO_TILE: none), shading levels baked 0..2) | `[out_slot, pk.level as u32, 0, 0]` gpu.rs:705<br>`[2] = NO_TILE` gpu.rs:714<br>`[2] = tile` gpu.rs:752 | x 3 y 1 z 7 w 4 |
| `misc` | slot record: (skirt depth m, h_ref, geoid N at the anchor, 0) | `[(3.0 * s.cell_m).max(0.05) as f32, s.h_ref as f32, gn as f32, 0.0]` gpu.rs:706 | x 5 y 6 z 5 w 3 |
| `cpage_base` | the level V - 1 page when P = V, as page_base (slot -1: none, roots) | `[0, 0, 0, -1]` gpu.rs:707<br>`= [base(i0, ck.pi, sc), base(j0, ck.pj, sc), sc as i32, cslot as i32]` gpu.rs:733 | x 1 y 1 z 1 w 2 |
| `cpage_q` | (offset - h_ref, scale, 0, 0) of that page | `[0.0; 4]` gpu.rs:708<br>`= [(cp.dir.offset as f64 - s.h_ref) as f32, cp.dir.scale, 0.0, 0.0]` gpu.rs:734 | x 1 y 1 ; **free: zw** |
| `alb0` | albedo (terrain-0011) at level V + 2: (atlas texel x, y of vertex (0, 0), |  | x 3 y 3 z 3 w 3 |
| `alb1` | texels per vertex step, 1 = present); alb1 one level up (morph) |  | x 3 y 3 z 3 w 3 |
| `fine0` | terrain-0026: the level V + 1 page: (sample column, row of the cluster's corner cell, slot, 1 + the slot whose tile this job took, 0: none) |  | x 1 y 1 z 1 w 3 |
| `fine1` | and the level V + 2 page |  | x 1 y 1 z 1 w 1 |
| `fine_q` | their scales, 0, 0 | `[0.0; 4]` gpu.rs:711<br>`[k] = t.store.get(pk).unwrap().dir.scale` gpu.rs:750 | x 1 y 1 ; **free: zw** |

### `GenParams` (layers/terrain/shaders/terrain.slang), written as `layers/terrain/src/gpu.rs::GenParams`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `ls` | procgen LayerSeed state (3-word keys) of the terrain layer | `t.ls.state` gpu.rs:580<br>`t.ls.state` gpu_select.rs:1318 | x 1 y 1 z 1 w 1 |
| `counts` | (jobs, 0, 0, 0) | `[self.jobs.len() as u32, 0, 0, 0]` gpu.rs:580<br>`[self.jobs.len() as u32, 0, 0, 0]` gpu_select.rs:1318 | x 1 ; **free: yzw** |

### `SlotInfo` (layers/terrain/shaders/terrain.slang), written as `layers/terrain/src/gpu.rs::SlotInfo`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `misc` | (skirt depth m, h_ref, geoid N at the anchor, shading levels in the normal tile (terrain-0026; 0: none)) |  | x 5 y 6 z 5 w 3 |
| `lat` | (step in finest units, face, V, normal tile) |  | x 2 y 2 z 5 w 2 |
| `alb0` | GenJob.alb0, alb1 |  | x 3 y 3 z 3 w 3 |
| `alb1` |  |  | x 3 y 3 z 3 w 3 |

### `DrawUniforms` (layers/terrain/shaders/terrain.slang), written as `layers/terrain/src/gpu.rs::DrawUniforms`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `face` | face frames F (ECEF = F (1, u, v)), 3 columns per face | `face` gpu.rs:799 | x 3 y 3 z 3 ; **free: w** |
| `sun` | (direction to the sun, ECEF; intensity) | `[s.x, s.y, s.z, look.sun_intensity]` gpu.rs:801 | x 1 y 1 z 1 w 2 |
| `sky` | (rgb of sky light and haze, ambient strength) | `[look.sky[0], look.sky[1], look.sky[2], look.ambient]` gpu.rs:802 | x 2 y 2 z 2 w 1 |
| `haze` | (sigma0 per metre at sea level, scale height m, camera height m, \|camera\| in ECEF m) | `[look.haze_sigma0, look.haze_scale_h, (h_cam - gn) as f32, cam.pos.length() as f32]` gpu.rs:803<br>`= selection.haze` gpu.rs:601 | x 1 y 1 z 1 w 1 |
| `tint` | (0 data colours, 1 level debug colours, 2 normals; skirt depth scale; 1 = vertex normals only (terrain-0026); shading cell target px (terrain-0026)) | `[look.debug_levels as u32 as f32, 1.0, 0.0, 0.0]` gpu.rs:804<br>`[0] = 2.0` gpu.rs:605<br>`[1] = self.skirt_scale` gpu.rs:607 | x 2 y 1 z 1 w 1 |
| `morph` | (px per radian / target px, S0, S1, 1 = morph on) | `[0.0; 4]` gpu.rs:805<br>`= [(cam_sel.px_per_rad() / self.morph_target_px) as f32, crate::morph::S0 as f32, crate::morph::S1 a` gpu.rs:613 | x 1 y 2 z 1 w 1 |
| `eye` | selection camera minus projection camera (ECEF m; 0 except metrics) | `[0.0; 4]` gpu.rs:806<br>`= [e.x as f32, e.y as f32, e.z as f32, 0.0]` gpu.rs:615 | x 1 y 1 z 1 ; **free: w** |
| `up` | selection up (ECEF radial) and local stand-in clearance (m) | `{ let u = cam.pos.normalize(); [u.x as f32, u.y as f32, u.z as f32, fallback_clearance(cam.near)] }` gpu.rs:808<br>`= selection.up` gpu.rs:603 | x 4 y 4 z 4 w 1 |
| `bed` | relative ECEF to local displacement UV | `[[0.;4];2]` gpu.rs:807<br>`= self.bed` gpu.rs:602 | x 2 y 2 z 2 w 3 |

### `Frame` (layers/trees-broadleaf/shaders/broadleaf.slang), written as `layers/trees-broadleaf/src/pass.rs::FrameU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `enu_e` | xyz anchor ENU axes in ECEF | `v4(p.enu.x_axis, 0.)` pass.rs:1118 | x 5 y 5 z 5 ; **free: w** |
| `enu_n` |  | `v4(p.enu.y_axis, 0.)` pass.rs:1119 | x 5 y 5 z 5 ; **free: w** |
| `enu_u` |  | `v4(p.enu.z_axis, 0.)` pass.rs:1120 | x 6 y 6 z 6 ; **free: w** |
| `sun` | xyz: sun direction (ENU); w: radians per pixel | `[sun.x as f32, sun.y as f32, sun.z as f32, f.px_angle as f32]` pass.rs:1121 | x 14 y 14 z 13 w 1 |
| `sun_w` | rgb: terrain's direct weight S | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0]` pass.rs:1122 | x 6 y 6 z 6 ; **free: w** |
| `sky_w` | rgb: terrain's sky weight K, w: snow-covered ground fraction | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 1.0 - (-f.snow_depth_m / 0.028).exp()]` pass.rs:1123 | x 7 y 7 z 7 w 2 |
| `misc` | x: 1 = measured camera, -1 = measured caster; y: needle-spray terms off (pass.rs STW_SPRAY_OFF); z: spray cost experiments (STW_SPRAY_COST); w: 1 = broadleaf species are  | `[if st.canopy.is_empty() { 0.0 } else { 1.0 }, std::env::var("STW_SPRAY_OFF").ok().and_then(\|v\| v.` pass.rs:1130<br>`[0] = -u.misc[0]` pass.rs:1142 | x 3 y 1 z 1 w 1 |
| `plant_snow` | load, east/north wind in m/s, thaw | `f.plant_snow` pass.rs:1131 | x 6 y 2 z 2 w 2 |
| `wind_field` | layers/wind | `f.wind_field` pass.rs:1132 | x 3 y 3 z 3 w 3 |

### `Arch` (layers/trees-broadleaf/shaders/broadleaf.slang), written as `layers/trees-broadleaf/src/pass.rs::ArchU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `crown_c` | xyz: crown ellipsoid centre (archetype m); w: extinction per m | `[a.crown_c.x, a.crown_c.y, a.crown_c.z, a.k_ext]` pass.rs:637 | x 3 y 3 z 6 w 2 |
| `crown_r` | xyz: radii; w: species index | `[a.crown_r.x, a.crown_r.y, a.crown_r.z, a.species as f32]` pass.rs:637 | x 5 y 5 z 9 w 4 |

### `Spec` (layers/trees-broadleaf/shaders/broadleaf.slang), written as `layers/trees-broadleaf/src/pass.rs::SpecU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `refl` | rgb leaf reflectance; w: leaf shape | `[s.leaf_refl[0], s.leaf_refl[1], s.leaf_refl[2], s.leaf as u32 as f32]` pass.rs:643 | x 6 y 6 z 6 w 12 |
| `trans` | rgb leaf transmittance; w: leaf length over card edge | `[s.leaf_trans[0], s.leaf_trans[1], s.leaf_trans[2], s.leaf_len]` pass.rs:644 | x 5 y 5 z 5 w 9 |
| `bark` | rgb bark albedo; w: furrow depth | `[s.bark[0], s.bark[1], s.bark[2], s.furrow]` pass.rs:645 | x 3 y 3 z 3 w 5 |

### `Frame` (layers/trees-broadleaf/shaders/far_shadow.slang), written as `layers/trees-broadleaf/src/far_shadow.rs::FrameU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `u` | map plane axes in the anchor's ENU frame; w: minus the map centre (m) | `v4(axes[0], -centre[0])` far_shadow.rs:162 | x 1 y 1 z 1 w 1 |
| `v` |  | `v4(axes[1], -centre[1])` far_shadow.rs:163 | x 1 y 1 z 1 w 1 |
| `cam` | camera in that frame; w: half extent of this ring (m) | `v4(cam, HALF_M[ring])` far_shadow.rs:164 | x 1 y 1 z 1 w 1 |
| `leaf` | leaves per tree, smallest splat radius (m), foliage share, trunk width over height | `[SPLATS[ring] as f32, 0.7 * (2.0 * HALF_M[ring] / N as f64) as f32, foliage(leaf_off), TRUNK]` far_shadow.rs:165<br>`[LEAVES_PER_PX2, 0.0, self.shared.shadow.is_some() as u32 as f32, season]` pass.rs:1133<br>`[1] = CASTER_LEAF_M` pass.rs:1143 | x 4 y 2 z 1 w 1 |
| `rise` | height over that plane (m) = dot(xyz, position) + w | `rise.as_vec4().to_array()` far_shadow.rs:161 | x 1 y 1 z 1 w 1 |
| `fade` | outer and inner distance of the own trees' hand-over to the stand (m) | `[fade_m[0] as f32, fade_m[1] as f32, 0.0, 0.0]` far_shadow.rs:166 | x 2 y 1 ; **free: zw** |

### `LeafArch` (layers/trees-broadleaf/shaders/far_shadow.slang), written as `layers/trees-broadleaf/src/pass.rs::LeafArchU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `box` |  |  | x 1 y 1 z 1 w 1 |
| `crown_c` |  | `a.crown_c.extend(a.height_m).to_array()` pass.rs:557 | z 1 w 2 ; unread here: xy (a field of this name is read elsewhere in the folder) |
| `crown_r` |  | `a.crown_r.extend(a.species as f32).to_array()` pass.rs:558 | x 1 y 1 z 1 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `range` | x first leaf, y leaves, z twig length, w extinction per m (float bits) | `[range.0, range.1, c.shoot_m.to_bits(), a.k_ext.to_bits()]` pass.rs:559 | x 1 y 1 w 1 ; unread here: z (a field of this name is read elsewhere in the folder) |

### `Frame` (layers/trees-broadleaf/shaders/leaves.slang), written as `layers/trees-broadleaf/src/pass.rs::FrameU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `enu_e` |  | `v4(p.enu.x_axis, 0.)` pass.rs:1118 | x 4 y 4 z 4 ; **free: w** |
| `enu_n` |  | `v4(p.enu.y_axis, 0.)` pass.rs:1119 | x 4 y 4 z 4 ; **free: w** |
| `enu_u` |  | `v4(p.enu.z_axis, 0.)` pass.rs:1120 | x 4 y 4 z 4 ; **free: w** |
| `sun` | xyz sun direction (ENU); w radians per pixel | `[sun.x as f32, sun.y as f32, sun.z as f32, f.px_angle as f32]` pass.rs:1121 | x 3 y 3 z 5 w 3 |
| `sun_w` | direct weight S | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0]` pass.rs:1122 | x 3 y 3 z 3 ; **free: w** |
| `sky_w` | sky weight K; w snow-covered ground | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 1.0 - (-f.snow_depth_m / 0.028).exp()]` pass.rs:1123 | x 2 y 2 z 2 w 1 |
| `misc` |  | `[if st.canopy.is_empty() { 0.0 } else { 1.0 }, std::env::var("STW_SPRAY_OFF").ok().and_then(\|v\| v.` pass.rs:1130<br>`[0] = -u.misc[0]` pass.rs:1142 | unread here: xyzw (a field of this name is read elsewhere in the folder) |
| `plant_snow` |  | `f.plant_snow` pass.rs:1131 | unread here: xyzw (a field of this name is read elsewhere in the folder) |
| `wind_field` | layers/wind | `f.wind_field` pass.rs:1132 | x 5 y 5 z 5 w 5 |
| `leaf` | x leaves per squared pixel of tree height; y > 0: fixed caster element edge (m); z 1 = tree sun map bound; w day of year + the camera's elevation (m) / 10000 | `[SPLATS[ring] as f32, 0.7 * (2.0 * HALF_M[ring] / N as f64) as f32, foliage(leaf_off), TRUNK]` far_shadow.rs:165<br>`[LEAVES_PER_PX2, 0.0, self.shared.shadow.is_some() as u32 as f32, season]` pass.rs:1133<br>`[1] = CASTER_LEAF_M` pass.rs:1143 | x 1 y 6 z 1 w 3 |

### `LeafArch` (layers/trees-broadleaf/shaders/leaves.slang), written as `layers/trees-broadleaf/src/pass.rs::LeafArchU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `box` | xyz corner of the leaf box, w edge (archetype m) |  | x 1 y 1 z 1 w 1 |
| `crown_c` | xyz crown centre, w archetype height (m) | `a.crown_c.extend(a.height_m).to_array()` pass.rs:557 | x 2 y 2 z 3 w 3 |
| `crown_r` | xyz crown radii, w species | `a.crown_r.extend(a.species as f32).to_array()` pass.rs:558 | x 4 y 3 z 5 w 3 |
| `range` | x first leaf, y leaves, z length of a twig piece (m), w extinction per m (float bits) | `[range.0, range.1, c.shoot_m.to_bits(), a.k_ext.to_bits()]` pass.rs:559 | x 1 y 1 z 1 w 1 |

### `Spec` (layers/trees-broadleaf/shaders/leaves.slang), written as `layers/trees-broadleaf/src/pass.rs::LeafSpecU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `refl` | upper side diffuse reflectance; w blade length (m) | `v(s.leaf_refl, s.blade_m)` pass.rs:653 | x 18 y 18 z 18 w 19 |
| `under` | lower side; w blade width over length | `v(s.leaf_under, s.blade_w)` pass.rs:653 | x 1 y 1 z 1 w 1 |
| `trans` | transmittance; w widest point along the blade | `v(s.leaf_trans, s.blade_at)` pass.rs:653 | x 11 y 11 z 11 w 11 |
| `bark` | w stalk below the blade, over its length | `v(s.bark, s.leaf.petiole())` pass.rs:653 | x 1 y 1 z 1 w 1 |

### `Frame` (layers/trees-conifer/stand/shaders/shoots.slang), written as `layers/trees-conifer/stand/src/shoots.rs::FrameU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `enu_e` |  | `v4(enu.x_axis, 0.0)` shoots.rs:900 | x 2 y 2 z 2 ; **free: w** |
| `enu_n` |  | `v4(enu.y_axis, 0.0)` shoots.rs:901 | x 2 y 2 z 2 ; **free: w** |
| `enu_u` |  | `v4(enu.z_axis, 0.0)` shoots.rs:902 | x 2 y 2 z 2 ; **free: w** |
| `sun` | xyz: direction (ENU); w: radians per pixel | `v4(sun, f.px_angle as f32)` shoots.rs:903 | x 6 y 6 z 9 w 1 |
| `sun_w` |  | `[f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0]` shoots.rs:904 | x 7 y 7 z 7 ; unread here: w (a field of this name is read elsewhere in the folder) |
| `sky_w` | w: snow-covered ground fraction | `[f.sky_w[0], f.sky_w[1], f.sky_w[2], 1.0 - (-f.snow_depth_m / 0.028).exp()]` shoots.rs:905 | x 5 y 5 z 5 w 1 |
| `plant_snow` |  | `f.plant_snow` shoots.rs:906 | x 4 y 1 z 1 w 1 |
| `wind_field` | layers/wind | `f.wind_field` shoots.rs:907 | x 3 y 3 z 3 w 3 |
| `misc` | x: 1 in the sun map; y: 1 the sun map exists; z: debug | `[0.0, self.shared.sun_pipe.is_some() as u32 as f32, std::env::var("STW_NEEDLES_DEBUG").ok().and_then` shoots.rs:908<br>`[1.0, 1.0, 0.0, 0.0]` shoots.rs:913 | x 1 y 1 ; **free: zw** |

### `Arch` (layers/trees-conifer/stand/shaders/shoots.slang), written as `layers/trees-conifer/stand/src/shoots.rs::ArchU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `corner` | xyz corner of the shoots' box, w its edge | `t.corner.extend(t.edge).to_array()` shoots.rs:797 | x 1 y 1 z 1 w 1 |
| `crown` | height, crown centre height, crown radius, species | `[t.arch.height_m, t.arch.crown_c.z, t.arch.crown_r.x, t.arch.species as f32]` shoots.rs:797 | x 3 y 2 w 2 ; **free: z** |

### `Spec` (layers/trees-conifer/stand/shaders/shoots.slang), written as `layers/trees-conifer/stand/src/shoots.rs::SpecU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `refl` | w: needle length (m) | `v(refl, len)` shoots.rs:668 | x 2 y 2 z 2 w 2 |
| `under` | w: needle width (m) | `v(under, wid)` shoots.rs:669 | x 1 y 1 z 1 w 1 |
| `trans` | w: needles per metre | `v(trans, per_m)` shoots.rs:670 | x 2 y 2 z 2 w 1 |
| `bark` | w: needle angle from the twig | `v(bark, ang)` shoots.rs:671 | x 4 y 4 z 4 w 1 |
| `twig` | w: combing to the upper side | `v(twig, comb)` shoots.rs:672 | x 2 y 2 z 2 w 1 |
| `cone` | w: 1 round needles | `v(cone, round)` shoots.rs:673 | x 1 y 1 z 1 w 3 |

### `StandFrame` (layers/trees-conifer/stand/shaders/stand.slang), written as `layers/trees-conifer/stand/src/pass.rs::StandFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `camera` | xyz: camera ECEF (f32), w: radians per pixel | `= [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32]` pass.rs:536 | x 1 y 1 z 1 w 1 |
| `cam_units` | camera ECEF in 2^-8 m units, integer part | `= [fl.x as i32, fl.y as i32, fl.z as i32, 0]` pass.rs:539 | x 2 y 2 z 2 ; **free: w** |
| `cam_frac` | xyz: fractional units of the camera; w: number of octaves | `= [fr.x as f32, fr.y as f32, fr.z as f32, self.octaves.len().min(MAX_OCT) as f32]` pass.rs:541 | x 2 y 2 z 2 w 1 |
| `sun` | xyz: unit direction to the sun; w: 1 applies light.sun_vis | `= [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, f.sun_vis as u32 as f32]` pass.rs:542 | x 1 y 1 z 1 w 2 |
| `sun_w` | rgb: terrain's direct weight S; w: SPAN px | `= [f.sun_w[0], f.sun_w[1], f.sun_w[2], NORMAL_SPAN_PX]` pass.rs:543 | x 25 y 25 z 25 w 1 |
| `sky_w` | rgb: terrain's sky weight K; w: light.sky_vis 0 off, 1 on, 2 with bounce | `= [f.sky_w[0], f.sky_w[1], f.sky_w[2], if f.sky_vis { if f.sky_bounce { 2.0 } else { 1.0 } } else { ` pass.rs:544 | x 5 y 5 z 5 w 2 |
| `refl` | x: solar declination at the albedo set's window centre (rad), y: 1 deciduous communities leaf-off, z: diffuse share, w: 1 / RMS of gnoise3 | `= [solar_declination(self.albedo_centre_doy), f.leaf_off as u32 as f32, REF_DIFFUSE, 1.0 / GNOISE3_R` pass.rs:545 | x 3 y 3 z 2 w 1 |
| `ramp` | x, y: near fade (m) for every community; z, w: fade for communities drawn as trees nearer | `= [NEAR_FADE_M[0], NEAR_FADE_M[1], self.near_drawn_fade[0], self.near_drawn_fade[1]]` pass.rs:546 | x 1 y 1 z 1 w 1 |
| `shape` | x: edge half width (normalized z), y: max clump cover, z: distance (m) within which the near placement's table decides crown existence, w: crown sky visibility | `= [self.edge, MAX_CLUMP_COVER, 0.0, CROWN_SKY]` pass.rs:547 | x 1 y 4 ; **free: zw** |
| `limits` | x, y: ground reflectance min, max; z, w: view-mean factor bounds | `= [GROUND_MIN, GROUND_MAX, VIEW_MEAN_BOUNDS[0], VIEW_MEAN_BOUNDS[1]]` pass.rs:548 | x 4 y 4 z 3 w 3 |
| `topo` | x: insolation weight, y: concavity spacing (m), z, w: cliff slope fade (degrees) | `= [self.topo, TOPO_SPACING_M, CLIFF_SLOPE_DEG[0], CLIFF_SLOPE_DEG[1]]` pass.rs:549 | x 2 y 3 z 1 w 1 |
| `crowns` | x: cell size (m), y: log2 cell size in 2^-8 m units, z, w: crown radius in px for the crown term 0 and 1 | `= [CROWN_CELL_M, CROWN_CELL_M.log2() + 8.0, px[0], px[1]]` pass.rs:556 | x 9 y 1 z 1 w 1 |
| `crown_seed` | xyz: crown lattice seed | `= [self.crown_seed[0], self.crown_seed[1], self.crown_seed[2], 0]` pass.rs:561 | x 2 y 2 z 2 ; **free: w** |
| `dbg` | x: debug mode (0 off, 1 cover, 2 clump membership, 3 ground reflectance, 4 red: common factor used, 5 r concavity g shade-side insolation b not cliff, 6 crown pixels only | `= [self.debug[0], self.debug[1], self.debug[2], self.debug[3]]` pass.rs:562 | x 4 y 1 z 1 w 1 |
| `unmix` | x, y: 1 / open-matrix red, green; z: max cover; w: highest clump octave with per-pixel cover (trees-conifer-0018) | `= [1.0 / OPEN_MATRIX_RGB[0], 1.0 / OPEN_MATRIX_RGB[1], MAX_JUNE_COVER, PIXEL_CLUMP_MAX_W as f32]` pass.rs:563 | x 4 y 4 z 4 w 1 |
| `rock_ends` | geology's rock end member per lithology (linear rgb, w 1 where measured; ADR 0025) | `= e` pass.rs:579 | x 1 y 1 z 1 w 1 |
| `oct` | per octave: (seed s.xyz, w) | `[i] = [sd.s[0], sd.s[1], sd.s[2], *w]` pass.rs:595 | x 1 y 1 z 1 w 3 |
| `off` | per octave: (offset xyz, amplitude as float bits) | `[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], amp.to_bits()]` pass.rs:596 | x 1 y 1 z 1 w 1 |
| `hand` | x, y: handover to the near conifer instances, outer and inner (m); z: 1 instances on | `= [h[0] as f32, h[1] as f32, self.instances as u32 as f32, 0.0]` pass.rs:565 | x 2 y 1 z 2 ; **free: w** |
| `rock` | x: 1 reads geology.rock (ADR 0025); y: 1 class 1 drawn the old way (split composite, clumps; STW_ROCK1_SPLIT=1); z: 1 lidar crown shape on measured class 1 (STW_CROWN_SHA | `[0] = 1.0` pass.rs:580<br>`[1] = std::env::var("STW_ROCK1_SPLIT").is_ok_and(\|v\| v == "1") as u32 as f32` pass.rs:583<br>`[2] = (std::env::var("STW_CROWN_SHAPE").as_deref() != Ok("0")) as u32 as f32` pass.rs:585 | x 1 y 5 z 1 w 2 |
| `plant_snow` |  | `= f.plant_snow.unwrap_or([-1.0, 0.0, 0.0, 0.0])` pass.rs:587 | x 5 y 2 z 2 w 2 |
| `crowns_v` | trees-conifer-0091: x direct gain, y share of the sky and fill at the crown foot, z day of year The tree map (ADR 0090, spires.slang) | `= std::array::from_fn(\|i\| vol.get(i).copied().unwrap_or(CROWN_VOLUME[i]))` pass.rs:559<br>`[2] = f.doy` pass.rs:560 | x 1 y 2 z 2 ; **free: w** |
| `map_o` | xyz: camera from the map's anchor (east, north, up m); w: 1 where a map is up | `= q.as_vec3().extend(1.0).to_array()` pass.rs:569 | x 1 y 1 z 1 w 1 |
| `map_e` | east axis; w: the anchor's height |  | x 2 y 2 z 2 w 1 |
| `map_n` |  |  | x 2 y 2 z 2 ; **free: w** |
| `map_u` |  |  | x 2 y 2 z 2 ; **free: w** |
| `map_i0` | cell i: constant, e, n, ee |  | x 1 y 1 z 1 w 1 |
| `map_i1` | en, nn |  | x 1 y 1 ; **free: zw** |
| `map_j0` |  |  | x 1 y 1 z 1 w 1 |
| `map_j1` |  |  | x 1 y 1 ; **free: zw** |
| `map_rho` | needle crowns' reflectance | `= [self.needle_rho[0] * NEEDLE_LIT[0], self.needle_rho[1] * NEEDLE_LIT[1], self.needle_rho[2] * NEED` pass.rs:574 | x 1 y 1 z 1 ; **free: w** |
| `map_tau` | and transmittance | `= [tau[0] * NEEDLE_LIT[0], tau[1] * NEEDLE_LIT[1], tau[2] * NEEDLE_LIT[2], 0.0]` pass.rs:576 | x 1 y 1 z 1 ; **free: w** |
| `wind_field` | layers/wind; all zero holds the crowns still | `= f.wind_field` pass.rs:591 | x 1 y 1 z 1 w 1 |

### `LakeFrame` (layers/water-lakes/shaders/lakes.slang), written as `layers/water-lakes/src/pass.rs::LakeFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `sky_ratio` |  | `= [f.sky_ratio[0], f.sky_ratio[1], f.sky_ratio[2], f.water_sky.is_some() as u32 as f32]` pass.rs:1005 | x 2 y 2 z 2 w 1 |
| `water_sky` |  | `= grid` pass.rs:1006 | **free: xyzw** |
| `cam` | xyz: camera ECEF (f32); w: camera ellipsoidal height (m) | `= [c.x as f32, c.y as f32, c.z as f32, hc as f32]` pass.rs:1050 | x 1 y 1 z 1 w 2 |
| `up_c` | xyz: geodetic up at the camera; w: radius of curvature (m) | `= [up.x as f32, up.y as f32, up.z as f32, (rn + hc) as f32]` pass.rs:1051 | x 5 y 5 z 4 w 2 |
| `anchor_rel` | xyz: camera minus the noise anchor (m, ECEF axes); w: time (s, mod 2048) | `= [d.x as f32, d.y as f32, d.z as f32, f.time_s.rem_euclid(2048.0) as f32]` pass.rs:1058 | x 3 y 3 z 3 w 5 |
| `anchor_e` | xyz: anchor east; w: pre_exposure | `= [ae.x as f32, ae.y as f32, ae.z as f32, f.pre_exposure as f32]` pass.rs:1059 | x 4 y 4 z 4 w 8 |
| `anchor_n` | xyz: anchor north; w: px angle (rad) | `= [an.x as f32, an.y as f32, an.z as f32, f.px_angle as f32]` pass.rs:1060 | x 4 y 4 z 4 w 2 |
| `region` | (north deg, west deg, texels per deg, texel N-S size m) | `= [r.north as f32, r.west as f32, (1.0 / r.step_deg) as f32, texel_m]` pass.rs:1062 | x 1 y 1 z 2 w 1 |
| `region_size` | (cols, rows, coverage mips, shore unit m) | `= [r.cols as f32, r.rows as f32, self.cov_mips as f32, shore_unit(r)]` pass.rs:1063 | x 3 y 3 z 1 w 1 |
| `local_grid` | camera texel xy, east and north texels per metre | `= [ ((lon.to_degrees() - r.west) / r.step_deg) as f32, ((r.north - lat.to_degrees()) / r.step_deg) a` pass.rs:1069 | x 1 y 1 z 2 w 1 |
| `grid` | level grid: (north deg, west deg, cells per deg, cols) | `= [g.north as f32, g.west as f32, (1.0 / g.step_deg) as f32, g.cols as f32]` pass.rs:1077 | x 1 y 1 z 2 w 1 |
| `grid_size` | (rows, debug 2 reference Rrs R, G, B) | `= [g.rows as f32, 0.0, 0.0, 0.0]` pass.rs:1078 | x 1 y 1 z 1 w 1 |
| `wind` | (0, 0, 0, gust amplitude): the wind is per body (LakeGpu.wind) | `= [0.0, 0.0, 0.0, GUST_AMPLITUDE]` pass.rs:1080 | w 1 ; unread here: xyz (a field of this name is read elsewhere in the folder) |
| `fine` | (footprint m where the per-pixel test is full, where coverage is full, debug view 0/1/2, 0) | `= [FINE_FOOTPRINT_M[0], FINE_FOOTPRINT_M[1], debug, self.shared.scene as u32 as f32]` pass.rs:1089 | x 1 y 1 z 9 w 4 |
| `sun` | xyz: unit direction to the sun; w: 1 applies light.sun_vis | `= [s.x as f32, s.y as f32, s.z as f32, f.sun_vis as u32 as f32]` pass.rs:1094 | x 5 y 5 z 5 w 1 |
| `waves` | x: body id with explicit waves (0: none) | `= [body.id as f32, 0.0, 0.0, 0.0]` pass.rs:1300 | x 2 ; **free: yzw** |
| `wave_rel` | xyz: camera minus the body's wave anchor (m, ECEF axes) | `= [r.x as f32, r.y as f32, r.z as f32, 0.0]` pass.rs:1301 | x 2 y 2 z 2 ; **free: w** |
| `wave_e` | xyz: anchor east | `= [ae.x as f32, ae.y as f32, ae.z as f32, 0.0]` pass.rs:1302 | x 2 y 2 z 2 ; **free: w** |
| `wave_n` | xyz: anchor north | `= [an.x as f32, an.y as f32, an.z as f32, 0.0]` pass.rs:1303 | x 2 y 2 z 2 ; **free: w** |
| `wave_tile` | xyz: cascade tile lengths (m) | `= [l(0), l(1), l(2), 0.0]` pass.rs:1305 | x 6 y 4 z 2 w 2 |
| `wave_var0` | slope variance (up, cross) of cascades 0 and 1 | `= [var[0][0] as f32, var[0][1] as f32, var[1][0] as f32, var[1][1] as f32]` pass.rs:1306 | x 1 y 1 z 1 w 1 |
| `wave_var1` | xy: of cascade 2; z: per-term dump width in px (0: off); w: dump frame tag | `[2] = t.w as f32` pass.rs:1098<br>`[3] = t.step(gpu, &self.shared.terms) as f32` pass.rs:1099<br>`= [var[2][0] as f32, var[2][1] as f32, 0.0, 0.0]` pass.rs:1308 | x 1 y 1 z 3 w 1 |
| `long_var` | cumulative slope variance at radial cutoffs 20 and 8 | `= [var[3][0] as f32, var[3][1] as f32, var[4][0] as f32, var[4][1] as f32]` pass.rs:1307 | x 1 y 1 z 1 w 1 |
| `ridge` | pre-exposure, confidence | `= [old.exposure as f32, confidence as f32, 0., 0.]` pass.rs:1045 | x 1 y 1 ; **free: zw** |
| `inlet` | relative ECEF, body id | `[i] = (source.position - c).as_vec3().extend(source.body as f32).to_array()` pass.rs:1024 | x 1 y 1 z 1 w 1 |
| `inlet_flow` | discharge m^3/s, downstream EN, width m | `[i] = [source.discharge, axis[0], axis[1], source.width]` pass.rs:1026 | x 1 y 1 z 1 w 1 |
| `rain` |  | `= f.rain` pass.rs:1002 | x 2 y 1 z 1 ; **free: w** |
| `rain_origin` |  | `= f.rain_origin` pass.rs:1003 | x 1 y 1 z 1 ; **free: w** |
| `mirror_rel` | off-screen mirror: camera minus its anchor (m, ECEF axes); w: 1 when built | `= d.as_vec3().extend(1.0).to_array()` pass.rs:1204 | x 4 y 4 z 4 w 4 |
| `mirror_e` | w: 1 / shore map width (1/m) | `= e.as_vec3().extend((1.0 / (mirror::SHORE_N as f64 * mirror::SHORE_CELL_M)) as f32).to_array()` pass.rs:1205 | x 7 y 7 z 7 w 1 |
| `mirror_n` | w: share of snow on the land around | `= up.cross(e).as_vec3().extend(f.snow).to_array()` pass.rs:1206 | x 7 y 7 z 7 w 2 |
| `wind_field` | layers/wind | `= f.wind_field` pass.rs:1004 | x 2 y 2 z 3 w 2 |

### `LakeGpu` (layers/water-lakes/shaders/lakes.slang), written as `layers/water-lakes/src/pass.rs::LakeGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `level` | x: level (m, ellipsoidal; grid bodies add the grid), y: anomaly now (m), z: 1 = level grid, w: kind | `[b.level_m as f32, anom, b.grid.is_some() as u32 as f32, b.kind.code() as f32]` pass.rs:725 | x 1 y 2 z 2 ; **free: w** |
| `rrs` | rgb: deep band Rrs (1/sr); w: n_water | `[rrs[0], rrs[1], rrs[2], b.n_water]` pass.rs:726 | x 2 y 2 z 2 w 3 |
| `k` | rgb: band a + bb (1/m); w: max synthesized depth (m) | `[k[0], k[1], k[2], b.max_depth_m]` pass.rs:727 | x 7 y 7 z 7 w 6 |
| `bed` | x: synthesized bed slope; yzw: bottom albedo | `[b.bed_slope, alb[0], alb[1], alb[2]]` pass.rs:728 | x 3 y 2 z 2 w 2 |
| `wind` | xy: 10 m wind (east, north, m/s, toward); z: surfactant; w: fetch-limited slope variance factor | `body_wind(wind_vector(b, utc_hour), &fetch[b.id as usize])` pass.rs:729<br>`= [0.0, 0.0, 0.0, GUST_AMPLITUDE]` pass.rs:1080 | x 2 y 2 z 1 w 2 |
| `ice` | stage, ice thickness m, snow depth m, unused | `if matches!(b.kind, crate::WaterKind::FreshLake \| crate::WaterKind::Pond) { ice } else { [0.0; 4] }` pass.rs:730 | x 2 y 2 z 1 ; **free: w** |

### `WaveFrame` (layers/water-lakes/shaders/waves.slang), written as `layers/water-lakes/src/wave_pass.rs::WaveFrame`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `tile` | xyz: tile length of cascades 0..2 (m); w: unused | `[l(0), l(1), l(2), 0.0]` wave_pass.rs:105 | x 1 y 1 z 1 w 1 |
| `frac` | x: fraction of a second; yzw unused | `[t.frac as f32, 0.0, 0.0, 0.0]` wave_pass.rs:105 | x 1 ; **free: yzw** |

### `RiverFrame` (layers/water-rivers/shaders/river_surface.slang), written as `layers/water-rivers/src/pass.rs::RiverFrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `cam_minus_anchor` | xyz: camera ECEF minus anchor ECEF (m); w: time (s, mod 2048) | `[ d.x as f32, d.y as f32, d.z as f32, time_s.rem_euclid(2048.0) as f32, ]` pass.rs:58 | x 1 y 1 z 1 ; **free: w** |
| `east` | xyz: plane east axis (ECEF); w: cell size (m) | `[ east.x as f32, east.y as f32, east.z as f32, rivers.cell_m as f32, ]` pass.rs:64 | x 9 y 9 z 9 w 2 |
| `north` | xyz: plane north axis (ECEF); w: pad (m): max footprint is sqrt(2) x pad | `[ north.x as f32, north.y as f32, north.z as f32, rivers.pad_m as f32, ]` pass.rs:70 | x 9 y 9 z 9 w 1 |
| `grid` | (e0, n0, cols, rows) | `[ rivers.e0 as f32, rivers.n0 as f32, rivers.cols as f32, rivers.rows as f32, ]` pass.rs:76 | x 2 y 2 z 2 w 1 |
| `misc` | x: body row of rivers in the shared body table (as float), yzw: 0 | `[RIVER_BODY_ROW as f32, 0.0, 0.0, 0.0]` pass.rs:82 | x 1 ; unread here: yzw (a field of this name is read elsewhere in the folder) |

### `RiverSegment` (layers/water-rivers/shaders/river_surface.slang), written as `layers/water-rivers/src/lib.rs::SegmentGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `a` | e0 n0 e1 n1 (plane m) | `[2] = 7.4` blocks.rs:651<br>`[2] = 0.` blocks.rs:655<br>`[2] = 1.` falls.rs:387 | x 9 y 9 z 6 w 6 |
| `b` | h0 h1 (ellipsoidal m) half_width depth (m) | `[0] = 9.6` blocks.rs:650<br>`[1] = 9.6` blocks.rs:653<br>`[v[4], v[5], v[6], v[7]]` lib.rs:210 | x 3 y 3 z 8 w 2 |
| `c` | velocity (m/s, section mean) froude reach (uint bits) slope | `[3] = 0.06` blocks.rs:649<br>`[0] = 1.` falls.rs:388<br>`[v[8], v[9], v[10], v[11]]` lib.rs:211 | x 3 y 3 z 1 w 2 |
| `d` | chainage at a.xy (m, continuous along the chain) bed code (uint bits) chain (uint bits) 0 | `[0] = start` falls.rs:386<br>`[v[12], v[13], v[14], v[15]]` lib.rs:212<br>`[0.0, f32::from_bits(2), f32::from_bits(0), 0.0]` lib.rs:571 | x 3 y 3 z 1 w 1 |

### `RiverPassFrame` (layers/water-rivers/shaders/rivers.slang), written as `layers/water-rivers/src/pass.rs::PassFrameGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `sky_ratio` |  | `[f.sky_ratio[0], f.sky_ratio[1], f.sky_ratio[2], f.water_sky.is_some() as u32 as f32]` pass.rs:579 | x 4 y 4 z 4 ; **free: w** |
| `water_sky` |  | `f.water_sky.unwrap_or([[0.; 4]; 256])` pass.rs:580 | **free: xyzw** |
| `cam` | xyz: camera ECEF (f32); w: pre_exposure | `[c.x as f32, c.y as f32, c.z as f32, f.pre_exposure as f32]` pass.rs:582 | x 1 y 1 z 1 w 8 |
| `sun` | xyz: unit direction to the sun; w: 1 applies light.sun_vis | `[ f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, f.sun_vis as u32 as f32, ]` pass.rs:583 | x 5 y 5 z 5 w 3 |
| `misc` | x: px angle (rad); y: time (s, mod 2048); z: debug (1 = coverage); w: footprint mode (0 isotropic as 0004, 1 anisotropic) | `[ f.px_angle as f32, f.time_s.rem_euclid(2048.0) as f32, debug, if aniso == 1.0 && !self.rivers.natu` pass.rs:589 | x 2 y 8 z 9 w 2 |
| `rrs` | rgb: deep band Rrs (1/sr); w: n_water | `[CREEK_RRS[0], CREEK_RRS[1], CREEK_RRS[2], N_WATER]` pass.rs:595 | x 1 y 1 z 1 w 1 |
| `k` | rgb: band a + bb (1/m); w: whitewater onset, dissipation g S U (W/kg) | `[CREEK_K[0], CREEK_K[1], CREEK_K[2], FOAM_ONSET]` pass.rs:596 | x 1 y 1 z 1 ; **free: w** |
| `up_c` | xyz: geodetic up at the camera; w: radius of curvature + camera height (m) | `[up.x as f32, up.y as f32, up.z as f32, (rn + hc) as f32]` pass.rs:597 | x 3 y 3 z 3 w 1 |
| `cam_h` | x: camera ellipsoidal height (m); y: stone mask present | `[hc as f32, self.shared.stones.is_some() as u32 as f32, self.shared.scene.is_some() as u32 as f32, 0` pass.rs:606 | x 1 y 1 z 1 ; **free: w** |
| `obstacles` | xy: tangent-plane origin, z: inverse span, w: texels/m | `self.shared.wake_transform.get()` pass.rs:604 | x 2 y 2 z 8 w 3 |
| `sheet` | camera-relative mesh origin, w enables the patch | `self.shared.origin.map_or([0.; 4], \|o\| (o - c).as_vec3().extend(1.).to_array())` pass.rs:602 | x 1 y 1 z 1 w 1 |
| `inlet` | plane xy, discharge (L/s), suspended fines (g/s) | `f.inlet.map_or([0.; 4], \|(p, flow, load)\| { let (e, n) = self.rivers.plane(p); [e as f32, n as f32` pass.rs:598 | x 1 y 1 z 1 w 2 |
| `air_velocity` | ECEF m/s | `f.air_velocity.as_vec3().extend(0.).to_array()` pass.rs:603 | x 2 y 2 z 2 ; **free: w** |

### `AirFrame` (layers/weather/shaders/air_common.slang), written as `layers/weather/src/air.rs::AirGpu`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `east` | w: camera east of the anchor (m) | `v(east, e)` air.rs:430 | x 6 y 6 z 6 w 3 |
| `north` | w: camera north of the anchor (m) | `v(north, m)` air.rs:431 | x 6 y 6 z 6 w 3 |
| `up` | w: camera altitude (m) | `v(up, altitude)` air.rs:432 | x 4 y 4 z 4 w 4 |
| `grid` | half width of the map (m), ground texel (m), sky texel (m), frame index | `[(0.5 * N as f64 * TEXEL_M) as f32, TEXEL_M as f32, (N as f64 * TEXEL_M / f64::from(SKY_N)) as f32, ` air.rs:433 | x 10 y 2 z 1 w 1 |
| `size` | render w, h, march w, h | `[s.size.0 as f32, s.size.1 as f32, s.size.0.div_ceil(2) as f32, s.size.1.div_ceil(2) as f32]` air.rs:434 | x 4 y 4 z 2 w 2 |
| `sun` | direction, w: sin elevation | `v(f.sun, f.sun.dot(up))` air.rs:435 | x 5 y 5 z 5 w 3 |
| `beam` | rgb: pre-exposed normal irradiance at the ground | `[f.beam[0], f.beam[1], f.beam[2], 0.]` air.rs:436 | x 2 y 2 z 2 ; **free: w** |
| `sky` | rgb: pre-exposed sky irradiance on a level surface | `[f.sky[0], f.sky[1], f.sky[2], 0.]` air.rs:437 | x 1 y 1 z 1 ; **free: w** |
| `fog` | extinction (1/m), pool depth (m), patchiness, hill mist extinction (1/m) | `[0.0052 * pool.powf(1.4), 24. + 95. * pool, 0.62 * pool, 0.0042 * n.mist]` air.rs:438 | x 2 y 2 z 1 w 2 |
| `haze` | extinction (1/m), lid height over the valley floor (m), rain scale, rain threshold (tau) | `[0.00011 * n.haze * g.relief, 330., rain, n.threshold]` air.rs:439 | x 2 y 2 z 2 w 2 |
| `wind` | zw: shaft shear east, north (m per m fallen) | `[0., 0., (0.05 * f.wind[0]) as f32, (0.05 * f.wind[1]) as f32]` air.rs:440 | z 1 w 1 ; **free: xy** |
| `phase` | drifted ECEF noise phase of the anchor for the three periods, w: period (m) | `phase` air.rs:429 | x 1 y 1 z 1 w 1 |
| `band` | lowest ground, highest rain base, unused, unused | `[g.lowest, 0., 0., 0.]` air.rs:442 | x 1 ; **free: yzw** |

### `WetFrame` (layers/wetland/shaders/wetland.slang), written as `layers/wetland/src/pass.rs::FrameU`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `cam` | ECEF, pre_exposure | `v(c, f.pre_exposure)` pass.rs:297 | w 3 ; **free: xyz** |
| `sun` | direction, 1 applies light.sun_vis | `v(f.sun_dir, f.sun_vis as u32 as f64)` pass.rs:298 | x 5 y 5 z 5 w 2 |
| `up` | geodetic up at the camera, radius of curvature + height | `v(up, rn + hc)` pass.rs:299 | x 19 y 19 z 19 w 2 |
| `east` | plane axes; w: pixel angle | `v(east, f.px_angle)` pass.rs:300 | x 9 y 9 z 9 w 7 |
| `north` | w: time (s) | `v(north, f.time_s.rem_euclid(2048.0))` pass.rs:301 | x 9 y 9 z 9 w 2 |
| `axis` | plane up; w: sin of the sun's elevation | `v(axis, sin_el)` pass.rs:302 | x 5 y 5 z 5 w 3 |
| `cam_q` | camera plane position in its tile, camera height, plant base height offset | `[(e - tile.0 * TILE_M) as f32, (n - tile.1 * TILE_M) as f32, hc as f32, (h0 - hc) as f32]` pass.rs:303 | x 5 y 5 z 1 w 1 |
| `tile` | camera tile, grid origin | `[tile.0 as i32, tile.1 as i32, self.field.i0, self.field.j0]` pass.rs:304 | x 2 y 2 z 1 w 1 |
| `grid` | columns, rows, atlas columns, atlas rows | `[self.field.cols as i32, self.field.rows as i32, self.grid[0], self.grid[1]]` pass.rs:305 | x 2 y 1 z 3 w 1 |
| `wind` | plane m/s, plant origin from the camera's tile | `[f.wind.dot(east) as f32, f.wind.dot(north) as f32, (origin.0 - tile.0 * TILE_M) as f32, (origin.1 -` pass.rs:306 | x 4 y 4 z 1 w 1 |
| `sun_q` | horizontal unit direction to the sun (plane), cot of its elevation, 0 | `[(se / sl) as f32, (sn / sl) as f32, (sl / sin_el.max(0.02)) as f32, 0.0]` pass.rs:307 | x 3 y 3 z 2 ; **free: w** |
| `lake` | Great Salt Lake level at the camera, its slope in the plane, 1 if known | `f.lake.map_or([0.0; 4], \|l\| [(l[0] - hc) as f32, ((l[1] - l[0]) / 1000.0) as f32, ((l[2] - l[0]) /` pass.rs:308 | x 1 y 1 z 1 w 1 |

### `Plant` (layers/wetland/shaders/wetland.slang), written as `layers/wetland/src/plants.rs::Plant`

| field | meaning (comment in the shader) | written | read (places per component) |
|---|---|---|---|
| `pos` |  | `[(x - origin[0]) as f32, (y - origin[1]) as f32, (f64::from(base) - h0) as f32, height as f32]` plants.rs:92 | x 8 y 8 z 4 w 3 |
| `id` |  | `[(hash01(i, key, s + 9) * f64::from(1u32 << 24)) as u32, kind, ((k as f64 / total) as f32).to_bits()` plants.rs:93 | x 1 y 2 z 1 ; **free: w** |