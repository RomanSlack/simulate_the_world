//! Terrain shade for the haze (ADR 0305): the heights around the camera from terrain's data
//! pyramid, swept along the sunlight on the CPU into the shadow-top map of
//! `atmosphere.air_shadow`. Nothing here runs with the sun above 40 deg or a camera above 15 km.

use glam::DVec3;
use stw_atmosphere::air_shadow::{HeightGrid, TerrainShade};
use stw_atmosphere::sky_pass::{MapPlace, TERRAIN_SHADE_SIZE, TerrainPlace};
use stw_lighting_gi::f16_bits;
use stw_lighting_gi::horizon::surface_height;
use stw_planet_shape::{ecef_to_geodetic, enu_basis, normal_from_geodetic, normal_to_key};
use stw_terrain::PageStore;

use crate::horizon::Pages;

const N: usize = TERRAIN_SHADE_SIZE as usize;
/// 102 km across; the sun's half shadow behind a crest 20 km away is as wide.
const TEXEL_M: f64 = 200.0;
/// Data level read (38 m cells). A coarse mean cuts sharp crests down, and air next to them then
/// counts as sunlit right beside the sun, where haze is brightest.
const LEVEL: u8 = 18;
/// A new grid starts when the camera is this far from the centre of the last.
const MOVE_M: f64 = 6_000.0;
/// Rows of a new grid read per frame (2,048 heights: four per texel, the highest counts); the last grid serves until it is full.
const ROWS_PER_FRAME: usize = 1;
/// The map is swept again when the sun has moved this far (a shadow 10 km long moves 9 m).
const SUN_STEP_RAD: f64 = 0.000_9;
/// But not more often than this many frames (fast clock).
const SWEEP_FRAMES: u64 = 4;

struct Grid {
    centre: DVec3,
    east: DVec3,
    north: DVec3,
    up: DVec3,
    /// Ground height at the centre: height 0 of the map.
    h0: f64,
    rows: usize,
    g: HeightGrid,
}

impl Grid {
    fn new(src: &Pages, camera: DVec3) -> Self {
        let (lat, lon, _) = ecef_to_geodetic(camera);
        let up = normal_from_geodetic(lat, lon);
        let enu = enu_basis(up);
        let h0 = height(src, up);
        let centre = stw_planet_shape::WGS84.point_from_normal(up, h0);
        Self { centre, east: enu.x_axis, north: enu.y_axis, up, h0, rows: 0, g: HeightGrid { n: N, texel_m: TEXEL_M, h: vec![0.0; N * N] } }
    }

    fn read_rows(&mut self, src: &Pages, rows: usize) {
        let r = self.centre.length();
        for j in self.rows..(self.rows + rows).min(N) {
            let n = (j as f64 + 0.5 - 0.5 * N as f64) * TEXEL_M;
            for i in 0..N {
                let e = (i as f64 + 0.5 - 0.5 * N as f64) * TEXEL_M;
                let q = 0.25 * TEXEL_M;
                let top = [(-q, -q), (q, -q), (-q, q), (q, q)].map(|(x, y)| height(src, (self.up + (self.east * (e + x) + self.north * (n + y)) / r).normalize()));
                self.g.h[j * N + i] = (top.into_iter().fold(f64::NEG_INFINITY, f64::max) - self.h0) as f32;
            }
            self.rows = j + 1;
        }
    }
}

/// Data surface under the geodetic normal `n`.
fn height(src: &Pages, n: DVec3) -> f64 {
    let (k, _) = normal_to_key(n, 32);
    let s = (1u64 << (32 - LEVEL)) as f64;
    surface_height(src, k.face, LEVEL, k.i as f64 / s, k.j as f64 / s)
}

/// Share of the shade in use at a sun elevation (deg): full to 30, none from 40 up, where a
/// 35 deg slope casts none. Fades out from 1 to 2 deg below the horizon.
pub fn strength(el_deg: f64) -> f64 {
    ((40.0 - el_deg) / 10.0).clamp(0.0, 1.0) * (el_deg + 2.0).clamp(0.0, 1.0)
}

#[derive(Default)]
pub struct AirShadeFeed {
    ready: Option<Grid>,
    next: Option<Grid>,
    /// Sun direction and frame of the published map.
    swept: Option<(DVec3, u64)>,
    frame: u64,
}

impl AirShadeFeed {
    /// The map for this frame and, when it changed, its texels. `h` camera height above the
    /// ellipsoid, `h_atmo` above the atmosphere's ground (m).
    pub fn update(&mut self, store: &PageStore, camera: DVec3, sun: DVec3, h: f64, h_atmo: f64) -> Option<(TerrainPlace, Option<Vec<[u16; 2]>>)> {
        self.frame += 1;
        let el = sun.dot(camera.normalize()).clamp(-1.0, 1.0).asin();
        let strength = strength(el.to_degrees());
        if strength <= 0.0 || h_atmo > 15_000.0 {
            return None;
        }
        let src = Pages(store);
        let far = |g: &Grid| {
            let d = camera - g.centre;
            (d - g.up * d.dot(g.up)).length()
        };
        if self.next.is_none() && self.ready.as_ref().is_none_or(|g| far(g) > MOVE_M) {
            self.next = Some(Grid::new(&src, camera));
        }
        if let Some(g) = &mut self.next {
            let t = std::time::Instant::now();
            g.read_rows(&src, if self.ready.is_none() { N } else { ROWS_PER_FRAME });
            if self.ready.is_none() {
                eprintln!("stw: terrain shade of the air: first grid read in {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
            }
        }
        if self.next.as_ref().is_some_and(|g| g.rows == N) {
            self.ready = self.next.take();
            self.swept = None;
        }
        let g = self.ready.as_ref()?;
        let axes = |sun: DVec3| {
            let (e, n) = (sun.dot(g.east), sun.dot(g.north));
            let l = e.hypot(n).max(1e-9);
            ([e / l, n / l], sun.dot(g.up).clamp(-1.0, 1.0).asin())
        };
        let mut upload = None;
        if self.swept.is_none_or(|(s, f)| s.angle_between(sun) > SUN_STEP_RAD && self.frame >= f + SWEEP_FRAMES) {
            let (sh, el) = axes(sun);
            let t = TerrainShade::sweep(&g.g, sh, el, g.centre.length());
            upload = Some(t.t.iter().map(|t| t.map(f16_bits)).collect());
            self.swept = Some((sun, self.frame));
        }
        // Axes of the sun the map was swept for, not of this frame's.
        let ([e, n], el) = axes(self.swept?.0);
        let map = MapPlace { centre: g.centre - camera, axis_u: g.east * e + g.north * n, axis_v: g.north * e - g.east * n, half_m: 0.5 * N as f64 * TEXEL_M };
        Some((TerrainPlace { map, strength, zero_m: g.h0 - h + h_atmo, edge_m: 0.5 * TEXEL_M * el.tan().abs() + 5.0 }, upload))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn high_sun_costs_nothing() {
        assert_eq!(super::strength(40.0), 0.0);
        assert_eq!(super::strength(72.0), 0.0);
        assert_eq!(super::strength(5.0), 1.0);
        assert_eq!(super::strength(-5.0), 0.0);
        assert!((super::strength(-1.5) - 0.5).abs() < 1e-9);
    }
}
