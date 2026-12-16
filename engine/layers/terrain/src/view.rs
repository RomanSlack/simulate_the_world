//! Named views for renders and benches: camera from geodetic eye and target, a
//! fixed sun from azimuth and elevation at the target (the celestial layer is not
//! wired in; a fixed direction is enough for terrain shading), and haze settings.

use glam::{DVec3, UVec2};
use stw_core_coords::{CameraState, near_plane};
use stw_planet_shape::{ecef_to_geodetic, enu_basis, geodetic_to_ecef, normal_from_geodetic};

use crate::Terrain;
use crate::gpu::Look;

/// Broads Fork Twin Peaks summit: the 3DEP 2020 lidar maximum (3,452.6 m NAVD88,
/// UTM 12N 439009.5 E, 4493925.5 N), NAD83(2011) degrees (about 1 m from ITRF2014).
pub const TWIN_PEAKS: (f64, f64) = (40.593883, -111.720792);

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub name: &'static str,
    /// (lat deg, lon deg, ellipsoidal height m)
    pub eye: (f64, f64, f64),
    pub target: (f64, f64, f64),
    pub fov_deg: f64,
    /// Sun azimuth (deg from north, clockwise) and elevation at the target.
    pub sun_az_el: (f64, f64),
    pub haze_sigma0: f32,
    pub sky: [f32; 3],
    pub clear: [f64; 3],
    /// Eye and target heights are above the rendered ground (vertex level 32), not ellipsoidal.
    pub agl: bool,
}

pub fn views() -> Vec<View> {
    let (tl, tn) = TWIN_PEAKS;
    let sky = [0.55, 0.66, 0.82];
    let sky_clear = [0.30, 0.42, 0.66]; // linear; about (148, 175, 212) in sRGB
    vec![
        View {
            name: "twin-peaks-5km",
            eye: (40.630, -111.765, 3_500.0),
            target: (tl, tn, 3_100.0),
            fov_deg: 50.0,
            sun_az_el: (200.0, 32.0),
            haze_sigma0: 1.0 / 60_000.0,
            sky,
            clear: sky_clear,
            agl: false,
        },
        View {
            name: "twin-peaks-500m",
            eye: (tl + 0.0030, tn - 0.0038, 3_700.0),
            target: (tl - 0.0005, tn + 0.0005, 3_380.0),
            fov_deg: 60.0,
            sun_az_el: (200.0, 32.0),
            haze_sigma0: 1.0 / 60_000.0,
            sky,
            clear: sky_clear,
            agl: false,
        },
        View {
            name: "wasatch-front-50km",
            eye: (40.76, -112.33, 3_800.0),
            target: (40.60, -111.72, 2_000.0),
            fov_deg: 45.0,
            sun_az_el: (195.0, 28.0),
            haze_sigma0: 1.0 / 90_000.0,
            sky,
            clear: sky_clear,
            agl: false,
        },
        View {
            name: "orbit-limb",
            eye: (35.5, -118.5, 420_000.0),
            target: (41.5, -109.0, 0.0),
            fov_deg: 60.0,
            sun_az_el: (150.0, 18.0),
            haze_sigma0: 1.0 / 90_000.0,
            sky: [0.45, 0.60, 0.90],
            clear: [0.0, 0.0, 0.0],
            agl: false,
        },
        View {
            name: "orbit-2200km",
            eye: (28.0, -128.0, 2_200_000.0),
            target: (47.0, -106.0, 0.0),
            fov_deg: 55.0,
            sun_az_el: (210.0, 40.0),
            haze_sigma0: 1.0 / 90_000.0,
            sky: [0.45, 0.60, 0.90],
            clear: [0.0, 0.0, 0.0],
            agl: false,
        },
        View {
            name: "summit-0.6m",
            eye: (tl - 0.000_015, tn - 0.000_020, 0.6),
            target: (tl + 0.000_010, tn + 0.000_015, 0.0),
            fov_deg: 70.0,
            sun_az_el: (200.0, 32.0),
            haze_sigma0: 1.0 / 60_000.0,
            sky,
            clear: sky_clear,
            agl: true,
        },
    ]
}

pub fn by_name(name: &str) -> Option<View> {
    views().into_iter().find(|v| v.name == name)
}

/// Unit direction to the sun (ECEF) from azimuth and elevation at (lat, lon).
pub fn sun_dir(lat: f64, lon: f64, az_deg: f64, el_deg: f64) -> DVec3 {
    let b = enu_basis(normal_from_geodetic(lat.to_radians(), lon.to_radians()));
    let (az, el) = (az_deg.to_radians(), el_deg.to_radians());
    (b.x_axis * (az.sin() * el.cos()) + b.y_axis * (az.cos() * el.cos()) + b.z_axis * el.sin()).normalize()
}

impl View {
    pub fn camera(&self, t: &Terrain, width: u32, height: u32) -> CameraState {
        let (el, en, mut eh) = self.eye;
        let (tl, tn, mut th) = self.target;
        if self.agl {
            eh += t.height_at(el, en, 32).0;
            th += t.height_at(tl, tn, 32).0;
        }
        let eye = geodetic_to_ecef(el.to_radians(), en.to_radians(), eh);
        let tgt = geodetic_to_ecef(tl.to_radians(), tn.to_radians(), th);
        let up = normal_from_geodetic(el.to_radians(), en.to_radians());
        let ground = if eh < 100_000.0 { t.height_at(el, en, if self.agl { 32 } else { 20 }).0 } else { 0.0 };
        let near = near_plane((eh - ground).max(0.1));
        CameraState::look_to(eye, tgt - eye, up, self.fov_deg.to_radians(), UVec2::new(width, height), near)
    }

    pub fn look(&self) -> Look {
        Look {
            sun: sun_dir(self.target.0, self.target.1, self.sun_az_el.0, self.sun_az_el.1),
            sun_intensity: 1.7,
            sky: self.sky,
            ambient: 0.40,
            haze_sigma0: self.haze_sigma0,
            haze_scale_h: 8_000.0,
            clear: self.clear,
            debug_levels: false,
        }
    }
}

// ---------------------------------------------------------------- S1 path at Twin Peaks

/// S1's camera path (spikes/s1-live-geometry, `camera_path`) transplanted to Twin
/// Peaks: 1,100 frames at 0.01 s; descent from 30 km to 100 m above ground at 447 m/s
/// (frames 0 to 299), 447 m/s at 100 m above ground (300 to 799, the stress case),
/// landing to 2 m above ground while slowing to 0.5 m/s (800 to 1,099). Heading
/// azimuth 112 degrees (up Broads Fork from the valley), ending next to the summit.
pub const FRAMES: usize = 1100;
pub const DT: f64 = 0.01;
pub const HEADING_DEG: f64 = 112.0;

pub struct Pose {
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub pitch: f64,
}

pub fn path(t: &Terrain) -> Vec<Pose> {
    // distance flown at each frame (S1's speeds), then placed so the last frame
    // is 60 m short of the summit along the heading
    let mut xs = Vec::with_capacity(FRAMES);
    let mut x = 0.0;
    let mut spec = Vec::with_capacity(FRAMES);
    for i in 0..FRAMES {
        let (alt, speed, pitch) = if i < 300 {
            let u = i as f64 / 299.0;
            (30_000.0 * (100.0f64 / 30_000.0).powf(u), 447.0, -60.0 + 45.0 * u)
        } else if i < 800 {
            (100.0, 447.0, -15.0)
        } else {
            let u = (i - 800) as f64 / 299.0;
            (100.0 * (2.0f64 / 100.0).powf(u), 447.0 * (0.5f64 / 447.0).powf(u), -15.0 - 15.0 * u)
        };
        x += speed * DT;
        xs.push(x);
        spec.push((alt, pitch));
    }
    let total = x + 60.0;
    let (lat0, lon0) = TWIN_PEAKS;
    let (az, m, n) = (HEADING_DEG.to_radians(), 6_363_000.0, 6_387_000.0);
    xs.iter()
        .zip(spec)
        .map(|(&x, (alt, pitch))| {
            let back = total - x; // metres before the summit
            let lat = lat0 - (back * az.cos() / m).to_degrees();
            let lon = lon0 - (back * az.sin() / (n * lat0.to_radians().cos())).to_degrees();
            // a smooth ground (level 20, about 6 m) at 100 m and above; the rendered
            // surface itself (vertex level 32) on landing, so the camera never ends below it
            let ground = if alt >= 100.0 { t.height_at(lat, lon, 20).0 } else { t.height_at(lat, lon, 20).0.max(t.height_at(lat, lon, 32).0) };
            Pose { lat, lon, alt: ground + alt, pitch }
        })
        .collect()
}

pub fn camera(p: &Pose, agl: f64, w: u32, h: u32) -> CameraState {
    camera_heading(p, HEADING_DEG, agl, w, h)
}

/// Camera at pose `p` with heading `heading_deg` (clockwise from north).
pub fn camera_heading(p: &Pose, heading_deg: f64, agl: f64, w: u32, h: u32) -> CameraState {
    let pos = geodetic_to_ecef(p.lat.to_radians(), p.lon.to_radians(), p.alt);
    let b = enu_basis(normal_from_geodetic(p.lat.to_radians(), p.lon.to_radians()));
    let (az, pi) = (heading_deg.to_radians(), p.pitch.to_radians());
    let dir: DVec3 = b.x_axis * (az.sin() * pi.cos()) + b.y_axis * (az.cos() * pi.cos()) + b.z_axis * pi.sin();
    CameraState::look_to(pos, dir, b.z_axis, 60f64.to_radians(), UVec2::new(w, h), near_plane(agl))
}

// ---------------------------------------------------------------- terrain-face-edge

/// `terrain-face-edge` (terrain-0004): 900 frames at 0.01 s flying north along
/// 111.72 W across the face 4 / face 2 cube edge (about 42.9 N, 255 km north of Twin
/// Peaks; ETOPO 2022 data plus refinement there): descent from 20 km to 150 m above
/// ground at 447 m/s, pitch -60 to -15 deg (frames 0 to 299), then 447 m/s at 150 m,
/// pitch -15 deg (300 to 899). The edge passes under the camera at frame 600.
pub const FACE_EDGE_FRAMES: usize = 900;
pub const FACE_EDGE_LON: f64 = -111.72;

/// Latitude (deg) where the face 4 / face 2 edge crosses `FACE_EDGE_LON`.
pub fn face_edge_lat() -> f64 {
    let face = |lat: f64| stw_planet_shape::cube::face_of(normal_from_geodetic(lat.to_radians(), FACE_EDGE_LON.to_radians()));
    let (mut lo, mut hi) = (40.0, 46.0);
    assert!(face(lo) == 4 && face(hi) == 2, "faces {} {}", face(lo), face(hi));
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if face(mid) == 4 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

pub fn face_edge_path(t: &Terrain) -> Vec<Pose> {
    let edge = face_edge_lat();
    let m = 6_363_000.0; // meridional radius of curvature near 43 N (enough for a path)
    (0..FACE_EDGE_FRAMES)
        .map(|i| {
            let (agl, pitch) = if i < 300 {
                let u = i as f64 / 299.0;
                (20_000.0 * (150.0f64 / 20_000.0).powf(u), -60.0 + 45.0 * u)
            } else {
                (150.0, -15.0)
            };
            let x = (i as f64 - 600.0) * 447.0 * DT; // metres north of the edge
            let lat = edge + (x / m).to_degrees();
            let ground = t.height_at(lat, FACE_EDGE_LON, 20).0.max(t.height_at(lat, FACE_EDGE_LON, 32).0);
            Pose { lat, lon: FACE_EDGE_LON, alt: ground + agl, pitch }
        })
        .collect()
}

/// Every frame's camera of a Dive path in `bench/paths` (stw.path/1) by name, at w x h,
/// kept at least 1 m above the rendered ground, near plane from the height above it
/// (moved here from `terrain-crack-bench` in terrain-0010).
pub fn dive_cameras(t: &Terrain, name: &str, w: u32, h: u32) -> Vec<CameraState> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/paths");
    let text = std::fs::read_to_string(root.join(format!("{name}.path.toml"))).unwrap_or_else(|e| panic!("path {name}: {e}"));
    let pf = stw_flight_camera::PathFile::parse(&text).expect("stw.path/1");
    (0..pf.frame_count())
        .map(|n| {
            let cs = stw_flight_camera::evaluate_path(&pf, n);
            let (lat, lon, h_e) = ecef_to_geodetic(cs.position);
            let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
            let ground = if h_e < 100_000.0 { t.height_at(lat, lon, 32).0 } else { -1e9 };
            let mut pos = cs.position;
            if h_e < ground + 1.0 {
                pos += cs.position.normalize() * (ground + 1.0 - h_e);
            }
            let agl = (h_e.max(ground + 1.0) - ground).min(1e7);
            CameraState { pos, rot: cs.orientation, fov_y: cs.fov_y_rad as f64, viewport: UVec2::new(w, h), near: near_plane(agl), cell: [0; 3], in_cell: DVec3::ZERO }
        })
        .collect()
}
