//! The snow-ice field for one world instant (`pipeline/snow/build.py`, format
//! `stw-snow-field/1`), CPU sampling and the regional mean for the atmosphere (ADR 0016).

use std::path::{Path, PathBuf};

/// `$STW_DATA/derived/snow-ice/field/v1`.
pub fn field_dir() -> PathBuf {
    let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
    data.join("derived/snow-ice/field/v1")
}

/// Snow with no recorded age: a week and a half (the shader's value outside the region).
const UNKNOWN_AGE_DAYS: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldSample {
    /// Snow-covered share of the ground (0..1).
    pub f_ground: f32,
    /// Share of ground snow seen from above (1 - k canopy).
    pub vis: f32,
    pub depth_m: f32,
    /// Days since the last snowfall of at least 3 mm SWE (None: no snow, or outside the region).
    pub age_days: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct SnowField {
    pub key: String,
    /// UTC instant (y, mo, d, h, mi).
    pub instant: (i32, u32, u32, u32, u32),
    /// (south, north, west, east) degrees of the region box.
    pub box_deg: [f64; 4],
    pub res_deg: f64,
    pub width: usize,
    pub height: usize,
    /// RGBA8 per cell, row 0 = north edge.
    pub region: Vec<[u8; 4]>,
    /// R8, 7200 x 1800, 0.05 deg, row 0 = 90 N, column 0 = 180 W.
    pub global: Vec<u8>,
    pub meta: serde_json::Value,
}

/// `YYYYMMDDTHHMM` of an instant.
pub fn key_of(utc: (i32, u32, u32, u32, u32)) -> String {
    format!("{:04}{:02}{:02}T{:02}{:02}", utc.0, utc.1, utc.2, utc.3, utc.4)
}

fn parse_key(k: &str) -> Option<(i32, u32, u32, u32, u32)> {
    if k.len() != 13 || k.as_bytes()[8] != b'T' {
        return None;
    }
    Some((k[0..4].parse().ok()?, k[4..6].parse().ok()?, k[6..8].parse().ok()?, k[9..11].parse().ok()?, k[11..13].parse().ok()?))
}

/// Minutes since 2000-01-01 (proleptic Gregorian, for nearest-field lookup only).
fn minutes(t: (i32, u32, u32, u32, u32)) -> i64 {
    let (y, m, d) = (t.0 as i64, t.1 as i64, t.2 as i64);
    let (y2, m2) = if m <= 2 { (y - 1, m + 12) } else { (y, m) };
    let days = 365 * y2 + y2 / 4 - y2 / 100 + y2 / 400 + (153 * (m2 - 3) + 2) / 5 + d;
    days * 1440 + t.3 as i64 * 60 + t.4 as i64
}

/// Offset and path of the field nearest to `want` (minutes). Midway between two the earlier one
/// wins: the order in which the disk lists them must not decide.
fn nearest(fields: impl Iterator<Item = (i64, PathBuf)>, want: i64) -> Option<(i64, PathBuf)> {
    fields.map(|(t, p)| (t - want, p)).min_by_key(|(off, _)| (off.abs(), *off))
}

impl SnowField {
    pub const GLOBAL_W: usize = 7200;
    pub const GLOBAL_H: usize = 1800;

    pub fn load(dir: &Path) -> Result<Self, String> {
        let key = dir.file_name().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        let read = |name: &str| std::fs::read(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()));
        let cut = |name: &str, got: usize, want: usize| format!("{}: cut short or damaged, {got} bytes, expected {want}", dir.join(name).display());
        let meta: serde_json::Value = serde_json::from_slice(&read("meta.json")?).map_err(|e| format!("{}: {e}", dir.join("meta.json").display()))?;
        if meta["format"] != "stw-snow-field/1" {
            return Err(format!("{}: not stw-snow-field/1", dir.display()));
        }
        let r = &meta["region"];
        let b = r["box_lat_lat_lon_lon"].as_array().ok_or_else(|| format!("{}: no region box", dir.join("meta.json").display()))?;
        let bf = |i: usize| b[i].as_f64().unwrap_or(0.0);
        let (width, height) = (r["width"].as_u64().unwrap_or(0) as usize, r["height"].as_u64().unwrap_or(0) as usize);
        let raw = read("region.rgba8")?;
        if raw.len() != width * height * 4 {
            return Err(cut("region.rgba8", raw.len(), width * height * 4));
        }
        let global = read("global.r8")?;
        if global.len() != Self::GLOBAL_W * Self::GLOBAL_H {
            return Err(cut("global.r8", global.len(), Self::GLOBAL_W * Self::GLOBAL_H));
        }
        Ok(SnowField {
            instant: parse_key(&key).ok_or_else(|| format!("field dir name {key} is not YYYYMMDDTHHMM"))?,
            key,
            box_deg: [bf(0), bf(1), bf(2), bf(3)],
            res_deg: r["res_deg"].as_f64().unwrap_or(1.0 / 120.0),
            width,
            height,
            region: raw.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(),
            global,
            meta,
        })
    }

    /// No measured snow anywhere (summer): 1 degree round the Wasatch at the region resolution.
    pub fn bare(instant: (i32, u32, u32, u32, u32)) -> Self {
        SnowField { key: key_of(instant), instant, box_deg: [40.0, 41.0, -112.0, -111.0], res_deg: 1.0 / 120.0, width: 120, height: 120, region: vec![[0, 255, 0, 255]; 120 * 120], global: vec![0; Self::GLOBAL_W * Self::GLOBAL_H], meta: serde_json::Value::Null }
    }

    /// The field built for the world instant `utc`, or the nearest one within
    /// `max_minutes` (ADR 0020: a dated layer never silently uses another date; the
    /// offset is returned so the app can report it).
    pub fn for_instant(utc: (i32, u32, u32, u32, u32), max_minutes: i64) -> Result<(Self, i64), String> {
        let (path, off) = Self::path_for_instant(utc, max_minutes)?;
        Ok((Self::load(&path)?, off))
    }

    /// Select the same field as for_instant without reading its rasters.
    pub fn path_for_instant(utc: (i32, u32, u32, u32, u32), max_minutes: i64) -> Result<(PathBuf, i64), String> {
        let want = minutes(utc);
        let dir = field_dir();
        let fields = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten();
        let best = nearest(fields.filter_map(|e| Some((minutes(e.file_name().to_str().and_then(parse_key)?), e.path()))), want);
        match best {
            Some((off, p)) if off.abs() <= max_minutes => Ok((p, off)),
            Some((off, p)) => Err(format!("no snow field within {max_minutes} min of {}: nearest {} ({off} min); build one with pipeline/snow (snow.snodas, snow.modis, snow.build)", key_of(utc), p.display())),
            None => Err(format!("no snow fields in {}", dir.display())),
        }
    }

    /// Bilinear sample at (lat, lon) in degrees, region inside the box, global outside, blended
    /// over `EDGE_DEG` inside the box edge as in the shader.
    pub fn sample(&self, lat: f64, lon: f64) -> FieldSample {
        let [s, n, w, e] = self.box_deg;
        let g = self.global_at(lat, lon);
        if lat <= s || lat >= n || lon <= w || lon >= e {
            return FieldSample { f_ground: g, vis: 1.0, depth_m: 0.0, age_days: None };
        }
        let x = (lon - w) / self.res_deg - 0.5;
        let y = (n - lat) / self.res_deg - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let at = |i: f64, j: f64| self.region[(j.clamp(0.0, self.height as f64 - 1.0) as usize) * self.width + i.clamp(0.0, self.width as f64 - 1.0) as usize];
        let c = [at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0)];
        let wts = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        let ch = |k: usize| c.iter().zip(wts).map(|(v, w)| v[k] as f32 / 255.0 * w).sum::<f32>();
        // Age of the snow among the four cells, not of the nearest cell: that one jumped by days
        // (and all snow on the plants with it) halfway between two cells.
        let (mut age, mut snowy) = (0.0f32, 0.0f32);
        for (v, w) in c.iter().zip(wts).filter(|(v, _)| v[0] > 0) {
            age += w * if v[3] == 255 { UNKNOWN_AGE_DAYS } else { v[3] as f32 * 0.25 };
            snowy += w;
        }
        let wb = ((lat - s).min(n - lat).min(lon - w).min(e - lon) as f32 / crate::pass::EDGE_DEG).min(1.0);
        let mix = |a: f32, b: f32| a + (b - a) * wb;
        FieldSample { f_ground: mix(g, ch(0)), vis: mix(1.0, ch(1)), depth_m: ch(2).powi(2) * 4.0 * wb, age_days: (snowy > 0.0).then(|| mix(UNKNOWN_AGE_DAYS, age / snowy)) }
    }

    fn global_at(&self, lat: f64, lon: f64) -> f32 {
        if lat < 0.0 {
            return 0.0;
        }
        let i = (((lon + 180.0).rem_euclid(360.0) / 0.05) as usize).min(Self::GLOBAL_W - 1);
        let j = (((90.0 - lat) / 0.05) as usize).min(Self::GLOBAL_H - 1);
        self.global[j * Self::GLOBAL_W + i] as f32 / 255.0
    }

    /// Mean visible snow cover and mean snow albedo over a disc (ADR 0016 regional ground
    /// albedo): 24 x 12 samples on rings out to `radius_m`, area weighted.
    pub fn regional(&self, lat_deg: f64, lon_deg: f64, radius_m: f64) -> (f32, [f32; 3]) {
        let (mut cov, mut wsum, mut alb) = (0.0f64, 0.0f64, [0.0f64; 3]);
        let r_e = 6.371e6;
        for ri in 0..12 {
            let r = radius_m * (ri as f64 + 0.5) / 12.0;
            for ai in 0..24 {
                let a = std::f64::consts::TAU * ai as f64 / 24.0;
                let lat = lat_deg + (r * a.cos() / r_e).to_degrees();
                let lon = lon_deg + (r * a.sin() / (r_e * lat_deg.to_radians().cos().max(0.05))).to_degrees();
                let s = self.sample(lat, lon);
                let c = (s.f_ground * s.vis) as f64;
                let al = crate::albedo(s.age_days.unwrap_or(UNKNOWN_AGE_DAYS));
                cov += c * r;
                wsum += r;
                for k in 0..3 {
                    alb[k] += c * r * al[k] as f64;
                }
            }
        }
        let c = cov / wsum.max(1e-12);
        let a = if cov > 0.0 { alb.map(|x| (x / cov) as f32) } else { crate::ALBEDO_FRESH };
        (c as f32, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_that_was_cut_short_names_the_file() {
        let root = std::env::temp_dir().join(format!("stw-snow-files-{}", std::process::id()));
        let dir = root.join("20120625T2100");
        std::fs::create_dir_all(&dir).unwrap();
        let meta = r#"{"format":"stw-snow-field/1","region":{"box_lat_lat_lon_lon":[40,41,-112,-111],"width":2,"height":2}}"#;
        std::fs::write(dir.join("meta.json"), meta).unwrap();
        std::fs::write(dir.join("region.rgba8"), [0; 16]).unwrap();
        std::fs::write(dir.join("global.r8"), vec![0; SnowField::GLOBAL_W * SnowField::GLOBAL_H]).unwrap();
        assert_eq!(SnowField::load(&dir).err(), None);
        for name in ["global.r8", "region.rgba8", "meta.json"] {
            std::fs::write(dir.join(name), [b'{'; 15]).unwrap();
            let e = SnowField::load(&dir).err().unwrap_or_default();
            assert!(e.contains(dir.join(name).to_str().unwrap()), "{name}: {e}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn day_minutes_are_continuous() {
        assert_eq!(minutes((2026, 3, 1, 0, 0)) - minutes((2026, 2, 28, 0, 0)), 1440);
        assert_eq!(minutes((2024, 3, 1, 0, 0)) - minutes((2024, 2, 28, 0, 0)), 2880);
        assert_eq!(minutes((2027, 1, 1, 0, 0)) - minutes((2026, 12, 31, 23, 0)), 60);
        assert_eq!(parse_key("20261207T2030"), Some((2026, 12, 7, 20, 30)));
    }

    /// 2013-02-01T03:00 lies 12 h from two real fields: directory order chose the snow.
    #[test]
    fn a_tie_between_two_fields_does_not_depend_on_the_disk() {
        let day = |d: u32| (minutes((2013, 1, d, 15, 0)), PathBuf::from(d.to_string()));
        let want = minutes((2013, 1, 31, 3, 0));
        for order in [[day(30), day(31)], [day(31), day(30)]] {
            assert_eq!(nearest(order.into_iter(), want), Some((-720, "30".into())));
        }
        assert_eq!(nearest([day(30), day(31)].into_iter(), want + 1), Some((719, "31".into())));
    }

    /// 40 to 42 N, 112 to 110 W in 0.1 degree cells from `cell(column)`, white globe outside.
    fn field(cell: impl Fn(usize) -> [u8; 4]) -> SnowField {
        SnowField {
            key: String::new(),
            instant: (2013, 1, 31, 15, 0),
            box_deg: [40.0, 42.0, -112.0, -110.0],
            res_deg: 0.1,
            width: 20,
            height: 20,
            region: (0..400).map(|k| cell(k % 20)).collect(),
            global: vec![255; SnowField::GLOBAL_W * SnowField::GLOBAL_H],
            meta: Default::default(),
        }
    }

    /// The snow on every plant near the camera follows this age. It jumped with the nearest cell.
    #[test]
    fn snow_age_has_no_step_between_two_cells() {
        // Half a day old west of -111, 8 days old east of it, then bare from -110.5.
        let f = field(|x| if x < 10 { [255, 255, 100, 2] } else if x < 15 { [255, 255, 100, 32] } else { [0, 255, 0, 255] });
        let age = |lon: f64| f.sample(41.0, lon).age_days.unwrap();
        for k in 0..200 {
            let lon = -111.5 + f64::from(k) * 0.005;
            assert!((age(lon + 0.005) - age(lon)).abs() < 0.5, "{lon}: {} then {} days", age(lon), age(lon + 0.005));
        }
        assert!((age(-111.3) - 0.5).abs() < 1e-4);
        // Half snow, half bare: the age is the snow's, as on the ground (`region_mips`).
        assert!((age(-110.49) - 8.0).abs() < 1e-3);
        assert_eq!(f.sample(41.0, -110.3).age_days, None);
    }

    /// The shader fades the region into the global field; the plants must not lose half a metre
    /// of snow in one step there.
    #[test]
    fn the_box_edge_is_no_step() {
        let f = field(|_| [128, 255, 100, 2]);
        let (out, edge, mid, inside) = (f.sample(41.0, -112.001), f.sample(41.0, -111.999), f.sample(41.0, -111.95), f.sample(41.0, -111.5));
        assert!((edge.f_ground - out.f_ground).abs() < 0.02 && edge.depth_m < 0.02, "{edge:?}");
        assert!((mid.depth_m / inside.depth_m - 0.5).abs() < 1e-3 && (inside.f_ground - 128.0 / 255.0).abs() < 1e-5);
    }

    /// The disc for the sky's ground light reaches across 180 degrees.
    #[test]
    fn regional_cover_is_the_same_on_both_sides_of_the_date_line() {
        let mut f = field(|_| [0; 4]);
        for (k, v) in f.global.iter_mut().enumerate() {
            *v = if k % SnowField::GLOBAL_W < SnowField::GLOBAL_W / 2 { 255 } else { 0 };
        }
        let (west, east) = (f.regional(66.0, 179.999, 1e6).0, f.regional(66.0, -179.999, 1e6).0);
        // 2 of the 24 directions run along the line itself.
        assert!((west - 0.5).abs() < 0.05 && (east - 0.5).abs() < 0.05, "{west} against {east}");
    }
}
