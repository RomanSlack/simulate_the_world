//! Weather snapshot `stw.clouds.snapshot/1`: decoding, column lookup, and the synthetic stand-in.
//!
//! File layout (written by `pipeline/clouds/build_snapshot.py`, little-endian):
//!
//! ```text
//! header, 90 bytes:
//!   magic "STWC", version u16 = 1, header_len u16 (90 + attribution bytes),
//!   nlon u16 = 1440, nlat u16 = 721, nlayers u8 = 3, source u8 (1 era5, 2 merra2, 3 synthetic),
//!   codec u8 (1 = zstd), reserved u8, valid_time i64 (unix seconds, UTC), id [u8; 32] (ASCII,
//!   zero padded), base_offset_m f32, height_step_m f32, wp_log10_min f32, wp_log10_max f32,
//!   payload_len u64 (compressed), raw_len u64, attribution_len u16
//! attribution string (UTF-8), then the zstd payload. Decompressed, planar arrays of nlat x nlon
//! (rows 90 N to 90 S, columns 0 to 359.75 E), for each layer (low, mid, high):
//!   cover u8 (/255), base u16, top u16 (metres above the WGS84 ellipsoid = offset + step q),
//!   wp u16 (in-cloud liquid + ice water path, g/m^2: 0 = none, else
//!           10^(min + (q - 1) / 65534 (max - min))),
//!   ice u8 (ice fraction of wp, /255), wind_u f16, wind_v f16 (m/s at the layer mid height)
//! then land u8 (land fraction, /255).
//! ```

use std::io::Read;

pub const NLON: usize = 1440;
pub const NLAT: usize = 721;
pub const N_LAYERS: usize = 3;
pub const GRID_DEG: f64 = 0.25;
const HEADER_LEN: usize = 90;
/// Depth of the boundary-layer cumulus layer (m): the most the deepest cloud can grow to.
pub const CU_LAYER_DEPTH_M: f32 = 2600.0;

/// Where a snapshot came from (header byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Era5,
    Merra2,
    Synthetic,
}

/// One layer's fields on the grid, decoded to physical units.
#[derive(Clone, Debug, Default)]
pub struct LayerGrid {
    /// Snapshot cover (ERA5 lcc / mcc / hcc).
    pub cover: Vec<f32>,
    /// Derived (calibrate.rs): cell-mean-preserving cover for unresolved coverage noise.
    /// Equal to `cover` until calibrated.
    pub cover_lod0: Vec<f32>,
    /// Derived (calibrate.rs): coverage-threshold offsets in noise units that make the
    /// generated fraction per cell match `cover`, [0] where only the 8 km coverage octave is
    /// resolved, [1] once the 4 km octave (and finer) is. Zero until calibrated.
    pub noise_offset: [Vec<f32>; 2],
    pub base_m: Vec<f32>,
    pub top_m: Vec<f32>,
    pub water_path_g_m2: Vec<f32>,
    pub ice_fraction: Vec<f32>,
    pub wind_u: Vec<f32>,
    pub wind_v: Vec<f32>,
}

/// A decoded weather snapshot (one valid time).
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub source: Source,
    /// Valid time, unix seconds UTC.
    pub valid_unix_s: i64,
    pub attribution: String,
    pub layers: [LayerGrid; N_LAYERS],
    pub land: Vec<f32>,
}

/// Snapshot values at one point (bilinear on the 0.25 deg grid).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayerColumn {
    pub cover: f64,
    pub cover_lod0: f64,
    pub noise_offset: [f64; 2],
    pub base_m: f64,
    pub top_m: f64,
    pub water_path_g_m2: f64,
    pub ice_fraction: f64,
    pub wind_u: f64,
    pub wind_v: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CloudColumn {
    pub layers: [LayerColumn; N_LAYERS],
    pub land: f64,
    /// Terrain height over its surroundings (km), where the caller has it (`Orography::at`); the
    /// snapshot itself leaves 0, no ridge forcing (ADR 0098).
    pub ridge_km: f64,
}

#[derive(Debug)]
pub enum SnapshotError {
    Io(std::io::Error),
    Format(String),
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnapshotError::Io(e) => write!(f, "snapshot io: {e}"),
            SnapshotError::Format(s) => write!(f, "snapshot format: {s}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

impl From<std::io::Error> for SnapshotError {
    fn from(e: std::io::Error) -> Self {
        SnapshotError::Io(e)
    }
}

/// IEEE half to f32 (exact).
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = match (exp, man) {
        (0, 0) => sign,
        (0, m) => {
            // subnormal: value = m * 2^-24
            let v = m as f32 * (1.0 / 16_777_216.0);
            return if sign != 0 { -v } else { v };
        }
        (31, 0) => sign | 0x7f80_0000,
        (31, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 112) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

fn rd<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    b[at..at + N].try_into().unwrap()
}

impl Snapshot {
    pub fn read_file(path: &std::path::Path) -> Result<Snapshot, SnapshotError> {
        Snapshot::from_bytes(&std::fs::read(path)?)
    }

    pub fn from_bytes(b: &[u8]) -> Result<Snapshot, SnapshotError> {
        let bad = |s: &str| SnapshotError::Format(s.to_string());
        if b.len() < HEADER_LEN || &b[0..4] != b"STWC" {
            return Err(bad("magic"));
        }
        let u16_at = |at| u16::from_le_bytes(rd(b, at));
        if u16_at(4) != 1 {
            return Err(bad("version"));
        }
        let header_len = u16_at(6) as usize;
        let (nlon, nlat) = (u16_at(8) as usize, u16_at(10) as usize);
        let (nl, src, codec) = (b[12], b[13], b[14]);
        if nlon != NLON || nlat != NLAT || nl as usize != N_LAYERS || codec != 1 {
            return Err(bad("grid, layers or codec"));
        }
        let valid = i64::from_le_bytes(rd(b, 16));
        let id = String::from_utf8_lossy(&b[24..56])
            .trim_end_matches('\0')
            .to_string();
        let f32_at = |at| f32::from_le_bytes(rd(b, at));
        let (off, step, lmin, lmax) = (f32_at(56), f32_at(60), f32_at(64), f32_at(68));
        let clen = u64::from_le_bytes(rd(b, 72)) as usize;
        let rlen = u64::from_le_bytes(rd(b, 80)) as usize;
        let alen = u16_at(88) as usize;
        if header_len != HEADER_LEN + alen || b.len() < header_len + clen {
            return Err(bad(&format!("cut short or damaged, {} bytes, the header asks for {}", b.len(), header_len + clen)));
        }
        let attribution = String::from_utf8_lossy(&b[HEADER_LEN..header_len]).to_string();
        let mut src_bytes = &b[header_len..header_len + clen];
        let mut dec = ruzstd::StreamingDecoder::new(&mut src_bytes)
            .map_err(|e| SnapshotError::Format(format!("zstd: {e}")))?;
        let mut raw = Vec::with_capacity(rlen);
        dec.read_to_end(&mut raw)?;
        let n = NLON * NLAT;
        if raw.len() != rlen || rlen != N_LAYERS * n * 12 + n {
            return Err(bad("payload size"));
        }
        let mut pos = 0usize;
        let mut take = |bytes_per: usize| {
            let s = &raw[pos..pos + bytes_per * n];
            pos += bytes_per * n;
            s.to_vec()
        };
        let u8s = |v: Vec<u8>, scale: f32| v.iter().map(|&x| x as f32 * scale).collect::<Vec<_>>();
        let u16s = |v: Vec<u8>| {
            v.chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>()
        };
        let mut layers: [LayerGrid; N_LAYERS] = Default::default();
        for layer in layers.iter_mut() {
            layer.cover = u8s(take(1), 1.0 / 255.0);
            layer.cover_lod0 = layer.cover.clone();
            layer.noise_offset = [vec![0.0; layer.cover.len()], vec![0.0; layer.cover.len()]];
            layer.base_m = u16s(take(2))
                .iter()
                .map(|&q| off + step * q as f32)
                .collect();
            layer.top_m = u16s(take(2))
                .iter()
                .map(|&q| off + step * q as f32)
                .collect();
            layer.water_path_g_m2 = u16s(take(2))
                .iter()
                .map(|&q| decode_wp(q, lmin as f64, lmax as f64) as f32)
                .collect();
            layer.ice_fraction = u8s(take(1), 1.0 / 255.0);
            layer.wind_u = u16s(take(2)).into_iter().map(f16_to_f32).collect();
            layer.wind_v = u16s(take(2)).into_iter().map(f16_to_f32).collect();
        }
        let land = u8s(take(1), 1.0 / 255.0);
        let source = match src {
            1 => Source::Era5,
            2 => Source::Merra2,
            3 => Source::Synthetic,
            _ => return Err(bad("source")),
        };
        // ADR 0098: the boundary-layer cumulus of pipeline/clouds/bl_cumulus.py carries a nominal
        // depth of 800 m, which cut every cloud to a pancake. Give its layer the room the cumulus
        // shape needs; each cloud's own depth follows from its width (density.rs).
        if id.ends_with("-blcu") {
            let g = &mut layers[0];
            for (top, base) in g.top_m.iter_mut().zip(&g.base_m) {
                *top = top.max(base + CU_LAYER_DEPTH_M);
            }
        }
        Ok(Snapshot {
            id,
            source,
            valid_unix_s: valid,
            attribution,
            layers,
            land,
        })
    }

    /// Bilinear lookup at geodetic latitude and longitude (degrees). Grid values are point values
    /// at the 0.25 deg nodes (ERA5 convention); longitude wraps, latitude clamps at the poles.
    pub fn column(&self, lat_deg: f64, lon_deg: f64) -> CloudColumn {
        let (idx, w) = bilinear_taps(lat_deg, lon_deg);
        let s = |v: &[f32]| -> f64 { (0..4).map(|k| w[k] * v[idx[k]] as f64).sum() };
        let mut c = CloudColumn {
            land: s(&self.land),
            ..Default::default()
        };
        for (l, g) in c.layers.iter_mut().zip(&self.layers) {
            *l = LayerColumn {
                cover: s(&g.cover),
                cover_lod0: s(&g.cover_lod0),
                noise_offset: [s(&g.noise_offset[0]), s(&g.noise_offset[1])],
                base_m: s(&g.base_m),
                top_m: s(&g.top_m),
                water_path_g_m2: s(&g.water_path_g_m2),
                ice_fraction: s(&g.ice_fraction),
                wind_u: s(&g.wind_u),
                wind_v: s(&g.wind_v),
            };
        }
        c
    }

    /// Deterministic synthetic snapshot (spec: "Until clouds-0004 lands, a synthetic snapshot
    /// generator (fixed fronts and cumulus fields) stands in"). Kept for tests that must run
    /// without `$STW_DATA`. Every field is a fixed piecewise-polynomial function of the grid
    /// index (no transcendental functions, so bytes are identical on every machine):
    /// * low: a smooth cover pattern with 6 bands of 15 deg latitude by 20 deg longitude
    ///   (0 to 0.95), base 600 m, top 1,600 m, 80 g/m^2, liquid;
    /// * mid: a 0.6-cover front band between 30 and 45 N and a cumulus field over the Wasatch
    ///   (39.5 to 41.5 N, 113 to 110.5 W: cover 0.4, base 4,600 m, top 7,000 m, 200 g/m^2,
    ///   ice fraction 0.2), elsewhere 0.1;
    /// * high: cover 0.3 everywhere, base 9 km, top 11 km, 10 g/m^2, ice;
    /// * winds 10 m/s eastward and 3 m/s northward at every layer; land fraction 1 west of the
    ///   Pacific coast box (from 125 W eastward to 70 W between 25 and 50 N), else 0.
    pub fn synthetic() -> Snapshot {
        let n = NLON * NLAT;
        let mut layers: [LayerGrid; N_LAYERS] = Default::default();
        for g in layers.iter_mut() {
            *g = LayerGrid {
                cover: vec![0.0; n],
                cover_lod0: Vec::new(),
                noise_offset: [Vec::new(), Vec::new()],
                base_m: vec![0.0; n],
                top_m: vec![0.0; n],
                water_path_g_m2: vec![0.0; n],
                ice_fraction: vec![0.0; n],
                wind_u: vec![10.0; n],
                wind_v: vec![3.0; n],
            };
        }
        let mut land = vec![0.0; n];
        // Smooth bump on [0, 1]: 16 t^2 (1 - t)^2, peak 1 at t = 0.5.
        let bump = |t: f64| 16.0 * t * t * (1.0 - t) * (1.0 - t);
        for i in 0..NLAT {
            let lat = 90.0 - GRID_DEG * i as f64;
            for j in 0..NLON {
                let lon = GRID_DEG * j as f64; // 0..360 E
                let lon_w = 360.0 - lon; // degrees west
                let k = i * NLON + j;
                let tb = (lat + 90.0).rem_euclid(15.0) / 15.0;
                let tl = lon.rem_euclid(20.0) / 20.0;
                let low = &mut layers[0];
                low.cover[k] = (0.95 * bump(tb) * (0.3 + 0.7 * bump(tl))) as f32;
                low.base_m[k] = 600.0;
                low.top_m[k] = 1600.0;
                low.water_path_g_m2[k] = 80.0;
                let mid = &mut layers[1];
                let wasatch = (39.5..=41.5).contains(&lat) && (110.5..=113.0).contains(&lon_w);
                let front = (30.0..=45.0).contains(&lat);
                mid.cover[k] = if wasatch {
                    0.4
                } else if front {
                    0.6
                } else {
                    0.1
                };
                mid.base_m[k] = 4600.0;
                mid.top_m[k] = 7000.0;
                mid.water_path_g_m2[k] = if wasatch { 200.0 } else { 60.0 };
                mid.ice_fraction[k] = 0.2;
                let high = &mut layers[2];
                high.cover[k] = 0.3;
                high.base_m[k] = 9000.0;
                high.top_m[k] = 11000.0;
                high.water_path_g_m2[k] = 10.0;
                high.ice_fraction[k] = 1.0;
                if (25.0..=50.0).contains(&lat) && (70.0..=125.0).contains(&lon_w) {
                    land[k] = 1.0;
                }
            }
        }
        for g in layers.iter_mut() {
            g.cover_lod0 = g.cover.clone();
            g.noise_offset = [vec![0.0; g.cover.len()], vec![0.0; g.cover.len()]];
        }
        Snapshot {
            id: "synthetic-1".into(),
            source: Source::Synthetic,
            valid_unix_s: 0,
            attribution: "synthetic stand-in (no data)".into(),
            layers,
            land,
        }
    }
}

pub(crate) const EAST_FRONT_LAT: f64 = 40.67;
pub const EAST_FRONT_LON: f32 = -111.773;
type Sounding = [(f32, f32, f32, f32, f32, f32, f32); N_LAYERS];
const EAST_FRONT: Sounding = [
    (0.82, 1250., 3560., 18., 1., -12., 2.),
    (0.96, 2850., 5840., 230., 0.62, -14., 2.),
    (0.45, 6250., 8460., 32., 0.98, -21., 4.),
];

// One weight per weather node. The same bilinear field controls the
// CPU sunlight estimate and the spare channel on the GPU.
pub(crate) fn front_node(k: usize) -> f32 {
    let lat = 90. - (k / NLON) as f64 * GRID_DEG;
    let dy = lat - EAST_FRONT_LAT;
    if dy.abs() > 3. { return 0.; }
    let dx = (k % NLON) as f64 * GRID_DEG - (360. + f64::from(EAST_FRONT_LON));
    if dx.abs() > 4. { return 0.; }
    let hav = (0.5 * dy.to_radians()).sin().powi(2)
        + lat.to_radians().cos() * EAST_FRONT_LAT.to_radians().cos() * (0.5 * dx.to_radians()).sin().powi(2);
    let km = 12742. * hav.sqrt().asin();
    let t = ((280. - km) / 200.).clamp(0., 1.);
    (t * t * (3. - 2. * t)) as f32
}

/// Weight of the regional weather controls at a geodetic surface normal.
pub fn front_weight(up: glam::DVec3) -> f64 {
    let (idx, w) = bilinear_taps(up.z.atan2(up.x.hypot(up.y)).to_degrees(), up.y.atan2(up.x).to_degrees());
    let mask = idx.map(front_node);
    if mask == [1.; 4] { return 1.; }
    (0..4).map(|j| w[j] * f64::from(mask[j])).sum()
}

/// Inject the local sounding after calibration, leaving the rest of
/// the analysis unchanged. Water paths are per cloudy area, so mix
/// their area means and recover the conditional path and ice fraction.
pub fn overlay_east_front(s: &mut Snapshot) {
    for (k, land) in s.land.iter_mut().enumerate() {
        let w = front_node(k);
        if w == 0. { continue; }
        let mix = |a: f32, b: f32| a * (1. - w) + b * w;
        *land = mix(*land, 1.);
        for (g, (cover, base, top, path, ice, u, v)) in s.layers.iter_mut().zip(EAST_FRONT) {
            let old = g.cover[k] * g.water_path_g_m2[k];
            let water = mix(old, cover * path);
            g.cover[k] = mix(g.cover[k], cover);
            g.cover_lod0[k] = mix(g.cover_lod0[k], cover);
            for off in &mut g.noise_offset { off[k] *= 1. - w; }
            g.ice_fraction[k] = if w == 1. { ice } else { mix(old * g.ice_fraction[k], cover * path * ice) / water };
            g.water_path_g_m2[k] = if w == 1. { path } else { water / g.cover[k] };
            // A dry level must not pull the incoming cloud to the ground.
            let blend = |a, b| if old > 0. { mix(a, b) } else { b };
            g.base_m[k] = blend(g.base_m[k], base);
            g.top_m[k] = blend(g.top_m[k], top);
            g.wind_u[k] = mix(g.wind_u[k], u);
            g.wind_v[k] = mix(g.wind_v[k], v);
        }
    }
    s.id = "wasatch-east".into();
    s.attribution.push_str(" + idealized Wasatch front");
}

/// Approximate the fraction of the approaching front between a local
/// scatterer and the sun. Project to each layer before estimating cover.
/// The GPU resolves the fine folds that this column average omits.
pub fn front_sun_column(mut col: CloudColumn, up: glam::DVec3, eye: f64, sun: glam::DVec3, elapsed: f64) -> CloudColumn {
    let weight = front_weight(up);
    if weight == 0. { return col; }
    let east = glam::DVec3::Z.cross(up).normalize_or_zero();
    let lon = up.y.atan2(up.x).to_degrees();
    let x = (lon - f64::from(EAST_FRONT_LON)) * 111320. * up.x.hypot(up.y) + 13. * elapsed;
    let slope = sun.dot(east) / sun.dot(up).max(0.02);
    for ((layer, lead), local) in col.layers.iter_mut().zip([0., 2300., 9200.]).zip(EAST_FRONT) {
        let z = (layer.base_m + layer.top_m) * 0.5;
        let t = (0.5 + (x + lead + (z - eye).max(0.) * slope) / 6000.).clamp(0., 1.);
        // Only the region's contribution is masked by the leading edge.
        let local_cover = if weight == 1. { layer.cover } else { (weight * f64::from(local.0)).min(layer.cover) };
        layer.cover -= local_cover * (1. - t * t * (3. - 2. * t));
    }
    col
}

/// Controlled mountain-weather cases for --clouds-snapshot. These are
/// idealized soundings. The bounded east front defaults to clear surroundings
/// when the caller has no calibrated background for overlay_east_front.
pub fn winter_deck(id: &str) -> Option<Snapshot> {
    // Cover, base and top (ellipsoid m), in-cloud path (g/m²), ice mass
    // fraction, east and north wind (m/s). Low ragged cap, main deck, ice.
    let sounding = match id {
        // The low layer bounds the potential saturation zone. The GPU
        // uses the measured relief and humidity pulse to locate condensate.
        "wasatch-upslope" => [
            (0.65, 2000., 5300., 160., 0., 8., 2.),
            (0., 0., 0., 0., 0., 0., 0.),
            (0., 0., 0., 0., 0., 0., 0.),
        ],
        // Distant precipitation, a ragged mixed-phase shelf, then ice.
        "wasatch-east" => EAST_FRONT,
        // Afternoon showers: deep towers on a flat base about 1.2 km over the
        // valley, a broken shelf spreading from them, thin ice above.
        "wasatch-shower" => [
            (0.60, 2560., 6900., 900., 0.05, 5., 2.),
            (0.30, 4700., 6100., 70., 0.35, 9., 4.),
            (0.35, 8900., 10400., 14., 1., 18., 7.),
        ],
        "winter-overcast" => [
            (0.57, 2880., 3740., 33., 0.37, 5., 1.),
            (0.99, 3540., 6260., 229., 0.59, 12., 5.),
            (0.77, 6130., 8850., 55., 0.96, 24., 7.),
        ],
        "winter-broken" => [
            (0.32, 3190., 4010., 24., 0.32, 5., 1.),
            (0.55, 4080., 5950., 75., 0.62, 12., 5.),
            (0.39, 6780., 8910., 26., 0.96, 24., 7.),
        ],
        _ => return None,
    };
    let n = NLON * NLAT;
    let layers = sounding.map(|(cover, base, top, path, ice, u, v)| LayerGrid {
        cover: vec![cover; n],
        cover_lod0: vec![cover; n],
        noise_offset: [vec![0.; n], vec![0.; n]],
        base_m: vec![base; n],
        top_m: vec![top; n],
        water_path_g_m2: vec![path; n],
        ice_fraction: vec![ice; n],
        wind_u: vec![u; n],
        wind_v: vec![v; n],
    });
    let mut s = Snapshot {
        id: id.into(),
        source: Source::Synthetic,
        valid_unix_s: 0,
        attribution: "Idealized mountain winter sounding".into(),
        layers,
        land: vec![1.; n],
    };
    if id == "wasatch-east" {
        for g in &mut s.layers {
            g.cover.fill(0.);
            g.cover_lod0.fill(0.);
            g.water_path_g_m2.fill(0.);
        }
        overlay_east_front(&mut s);
    }
    Some(s)
}

/// Grid indices and weights of the 4 bilinear taps at (lat, lon) degrees.
pub fn bilinear_taps(lat_deg: f64, lon_deg: f64) -> ([usize; 4], [f64; 4]) {
    let y = ((90.0 - lat_deg) / GRID_DEG).clamp(0.0, (NLAT - 1) as f64);
    let x = lon_deg.rem_euclid(360.0) / GRID_DEG;
    let i0 = (y.floor() as usize).min(NLAT - 2);
    let ty = y - i0 as f64;
    let jf = x.floor();
    let tx = x - jf;
    let j0 = (jf as usize) % NLON;
    let j1 = (j0 + 1) % NLON;
    let r0 = i0 * NLON;
    let r1 = (i0 + 1) * NLON;
    (
        [r0 + j0, r0 + j1, r1 + j0, r1 + j1],
        [
            (1.0 - tx) * (1.0 - ty),
            tx * (1.0 - ty),
            (1.0 - tx) * ty,
            tx * ty,
        ],
    )
}

pub fn decode_wp(q: u16, lmin: f64, lmax: f64) -> f64 {
    if q == 0 {
        0.0
    } else {
        10f64.powf(lmin + (q - 1) as f64 / 65534.0 * (lmax - lmin))
    }
}
