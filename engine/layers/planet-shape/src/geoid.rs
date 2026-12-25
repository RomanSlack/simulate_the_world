//! EGM2008 geoid undulation N (`planet-shape-0005`, Mapping point 5).
//!
//! Data: GeographicLib's `egm2008-2_5.pgm` (NGA EGM2008 evaluated on a 2.5
//! arc-minute grid, tide-free, WGS84; 8640 x 4321 big-endian u16 posts from
//! 90 N to 90 S and 0 E eastward, N = offset + scale x value with offset
//! -108 m and scale 0.003 m). It lives under `$STW_DATA/raw/egm2008/geoids/`
//! (never in git); provenance in `catalog/egm2008-2_5.stac.json`.
//!
//! CPU: bicubic (Catmull-Rom) on the 2.5' grid, 74.7 MB in memory as u16.
//! GPU: the same grid subsampled to a coarser step ([`GeoidGrid::subsample`]),
//! uploaded as an `R16Uint` texture and interpolated in
//! `shaders/planet_shape.slang` (`geoid_n_gpu`).
//!
//! Orthometric height `H = h - N` ([`to_orthometric`]).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A global geoid grid of u16 posts, rows from 90 N southward, columns from
/// 0 E eastward, pixel-is-point; `height` rows include both poles.
#[derive(Clone, Debug)]
pub struct GeoidGrid {
    pub width: usize,
    pub height: usize,
    /// N = offset + scale x raw, metres.
    pub offset: f64,
    pub scale: f64,
    pub data: Vec<u16>,
}

/// Default location of the 2.5' grid: `$STW_DATA/raw/egm2008/geoids/egm2008-2_5.pgm`
/// (`$STW_DATA` defaults to `/data/stw`).
pub fn default_grid_path() -> PathBuf {
    let root = std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into());
    Path::new(&root).join("raw/egm2008/geoids/egm2008-2_5.pgm")
}

impl GeoidGrid {
    /// Reads a GeographicLib geoid PGM (P5, 16-bit, `# Offset` and `# Scale`
    /// header comments).
    pub fn load_pgm(path: &Path) -> std::io::Result<Self> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?.read_to_end(&mut bytes)?;
        let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
        let mut pos = 0;
        let mut line = || -> Option<String> {
            let end = bytes[pos..].iter().position(|&b| b == b'\n')? + pos;
            let s = String::from_utf8_lossy(&bytes[pos..end]).into_owned();
            pos = end + 1;
            Some(s)
        };
        if line().as_deref() != Some("P5") {
            return Err(bad("not a P5 PGM"));
        }
        let (mut offset, mut scale) = (None, None);
        let dims = loop {
            let l = line().ok_or_else(|| bad("truncated header"))?;
            if let Some(c) = l.strip_prefix('#') {
                let mut it = c.split_whitespace();
                match (it.next(), it.next()) {
                    (Some("Offset"), Some(v)) => offset = v.parse::<f64>().ok(),
                    (Some("Scale"), Some(v)) => scale = v.parse::<f64>().ok(),
                    _ => {}
                }
            } else {
                break l;
            }
        };
        let mut d = dims.split_whitespace().map(|v| v.parse::<usize>());
        let (width, height) = match (d.next(), d.next()) {
            (Some(Ok(w)), Some(Ok(h))) => (w, h),
            _ => return Err(bad("bad dimensions")),
        };
        if line().as_deref() != Some("65535") {
            return Err(bad("expected maxval 65535"));
        }
        let body = &bytes[pos..];
        if body.len() != width * height * 2 {
            return Err(bad(&format!("cut short or damaged, {} bytes of heights, the header asks for {}", body.len(), width * height * 2)));
        }
        let data = body
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        Ok(GeoidGrid {
            width,
            height,
            offset: offset.ok_or_else(|| bad("missing Offset"))?,
            scale: scale.ok_or_else(|| bad("missing Scale"))?,
            data,
        })
    }

    /// Grid step in degrees.
    pub fn step_deg(&self) -> f64 {
        360.0 / self.width as f64
    }

    /// Bytes of the u16 posts.
    pub fn bytes(&self) -> usize {
        self.data.len() * 2
    }

    /// Every `factor`-th post in both directions (the coarser grids are
    /// nested in the 2.5' grid: 5' is factor 2, 15' is factor 6).
    pub fn subsample(&self, factor: usize) -> GeoidGrid {
        assert!(self.width.is_multiple_of(factor) && (self.height - 1).is_multiple_of(factor));
        let (w, h) = (self.width / factor, (self.height - 1) / factor + 1);
        let mut data = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                data.push(self.data[y * factor * self.width + x * factor]);
            }
        }
        GeoidGrid {
            width: w,
            height: h,
            offset: self.offset,
            scale: self.scale,
            data,
        }
    }

    /// Post value in metres at column `ix`, row `iy`, wrapping in longitude
    /// and reflecting across the poles (row -1 is row 1 at longitude + 180),
    /// as GeographicLib does.
    pub fn post(&self, ix: i64, iy: i64) -> f64 {
        let (w, h) = (self.width as i64, self.height as i64);
        let (mut ix, mut iy) = (ix, iy);
        if iy < 0 || iy >= h {
            iy = if iy < 0 { -iy } else { 2 * (h - 1) - iy };
            ix += w / 2;
        }
        let ix = ix.rem_euclid(w);
        self.offset + self.scale * self.data[(iy * w + ix) as usize] as f64
    }

    /// Fractional grid coordinates of (lat, lon) in degrees.
    fn grid_xy(&self, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
        let res = self.width as f64 / 360.0;
        let fx = lon_deg.rem_euclid(360.0) * res;
        let fy = (90.0 - lat_deg) * res;
        (fx, fy)
    }

    /// Bilinear interpolation, metres.
    pub fn n_bilinear(&self, lat_deg: f64, lon_deg: f64) -> f64 {
        let (fx, fy) = self.grid_xy(lat_deg, lon_deg);
        let (ix, iy) = (fx.floor(), fy.floor().min(self.height as f64 - 2.0));
        let (tx, ty) = (fx - ix, fy - iy);
        let (ix, iy) = (ix as i64, iy as i64);
        let a = self.post(ix, iy) * (1.0 - tx) + self.post(ix + 1, iy) * tx;
        let b = self.post(ix, iy + 1) * (1.0 - tx) + self.post(ix + 1, iy + 1) * tx;
        a * (1.0 - ty) + b * ty
    }

    /// Bicubic (Catmull-Rom, 4 x 4 posts) interpolation, metres.
    pub fn n_bicubic(&self, lat_deg: f64, lon_deg: f64) -> f64 {
        let (fx, fy) = self.grid_xy(lat_deg, lon_deg);
        let (ix, iy) = (fx.floor(), fy.floor().min(self.height as f64 - 2.0));
        let (wx, wy) = (catmull_rom(fx - ix), catmull_rom(fy - iy));
        let (ix, iy) = (ix as i64, iy as i64);
        let mut n = 0.0;
        for (j, wyj) in wy.iter().enumerate() {
            let mut row = 0.0;
            for (i, wxi) in wx.iter().enumerate() {
                row += wxi * self.post(ix - 1 + i as i64, iy - 1 + j as i64);
            }
            n += wyj * row;
        }
        n
    }
}

/// Catmull-Rom weights for the posts at -1, 0, 1, 2 given t in [0, 1).
pub fn catmull_rom(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

/// The 2.5' grid from [`default_grid_path`], loaded once. `None`, with a warning, if the file
/// is missing (fetch it with `tools/fetch_egm2008.sh`). Panics if it is there but damaged.
pub fn global_grid() -> Option<&'static GeoidGrid> {
    static GRID: OnceLock<Option<GeoidGrid>> = OnceLock::new();
    GRID.get_or_init(|| open_grid(&default_grid_path())).as_ref()
}

const FETCH: &str = "layers/planet-shape/tools/fetch_egm2008.sh";

fn open_grid(path: &Path) -> Option<GeoidGrid> {
    match GeoidGrid::load_pgm(path) {
        Ok(g) => Some(g),
        Err(e) if path.exists() => panic!("geoid {}: {e}: fetch it again with {FETCH}", path.display()),
        Err(e) => {
            eprintln!(
                "stw: WARNING: geoid {}: {e}; heights count from the ellipsoid, so sea level is up to 107 m off and coasts are wrong ({FETCH})",
                path.display()
            );
            None
        }
    }
}

/// EGM2008 geoid undulation N at geodetic latitude and longitude (radians),
/// metres: bicubic on the 2.5' grid. Panics if the grid is not installed.
pub fn geoid_n(lat: f64, lon: f64) -> f64 {
    global_grid()
        .expect("EGM2008 grid missing: run layers/planet-shape/tools/fetch_egm2008.sh")
        .n_bicubic(lat.to_degrees(), lon.to_degrees())
}

/// Orthometric height H = h - N (EGM2008), metres; `lat`, `lon` in radians.
pub fn to_orthometric(h: f64, lat: f64, lon: f64) -> f64 {
    h - geoid_n(lat, lon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toy() -> GeoidGrid {
        // 8 x 5 grid (45 degree step), N = 0.003 x (10 x row + col).
        let (w, h) = (8, 5);
        GeoidGrid {
            width: w,
            height: h,
            offset: 0.0,
            scale: 0.003,
            data: (0..h)
                .flat_map(|y| (0..w).map(move |x| (10 * y + x) as u16))
                .collect(),
        }
    }

    /// Missing goes on without a geoid (and says so); cut short stops.
    #[test]
    fn a_grid_that_was_cut_short_is_not_missing() {
        let path = std::env::temp_dir().join(format!("stw-geoid-{}.pgm", std::process::id()));
        assert!(open_grid(&path).is_none());
        let whole = [&b"P5\n# Offset -108\n# Scale 0.003\n2 2\n65535\n"[..], &[0u8; 8]].concat();
        std::fs::write(&path, &whole).unwrap();
        assert!(open_grid(&path).is_some());
        std::fs::write(&path, &whole[..whole.len() - 1]).unwrap();
        let p = path.clone();
        assert!(std::panic::catch_unwind(move || open_grid(&p).is_some()).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn posts_wrap_and_reflect() {
        let g = toy();
        assert_eq!(g.post(8, 1), g.post(0, 1));
        assert_eq!(g.post(-1, 2), g.post(7, 2));
        // Row -1 is row 1 on the opposite meridian.
        assert_eq!(g.post(0, -1), g.post(4, 1));
        assert_eq!(g.post(1, 5), g.post(5, 3));
    }

    #[test]
    fn interpolation_hits_posts_and_is_exact_on_linear_data() {
        let g = toy();
        // At a post both schemes return the post.
        assert!((g.n_bicubic(45.0, 90.0) - g.post(2, 1)).abs() < 1e-12);
        assert!((g.n_bilinear(45.0, 90.0) - g.post(2, 1)).abs() < 1e-12);
        // Between interior posts of data linear in x, both are exact.
        let mid = g.n_bicubic(0.0, 112.5); // between columns 2 and 3 on row 2
        assert!((mid - 0.003 * 22.5).abs() < 1e-12, "{mid}");
        let w = catmull_rom(0.37);
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-15);
    }

    #[test]
    fn subsample_keeps_nested_posts() {
        let g = toy();
        let s = g.subsample(2);
        assert_eq!((s.width, s.height), (4, 3));
        assert_eq!(s.post(1, 1), g.post(2, 2));
    }
}
