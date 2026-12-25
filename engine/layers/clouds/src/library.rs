//! Simulated cumulus (ADR 0183): cloud water volumes from our own convection solver
//! (`tools/cumulus-les`), `$STW_DATA/derived/clouds/cumulus-library.bin`. The file is made by code from
//! a sounding and a seed; `tools/cumulus-les/build.sh` rebuilds it. Used only with `STW_CLOUD_LIBRARY=1`;
//! otherwise cumulus keeps the shape of ADR 0098.
//!
//! Layout: `STWCLIB1`, u32 clouds, ages, nx, ny, nz, f32 voxel (m); 4 f32 per cloud (radius m, height m,
//! water g/m3 at 1, life s); then R8 texels of an atlas (nx x clouds, ny x ages, nz), square root of water.

use bytemuck::pod_read_unaligned;

pub const AGES: u32 = 8;
pub const SIDE: u32 = 64;
pub const TALL: u32 = 48;

#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub clouds: u32,
    pub voxel_m: f32,
    /// 4 floats per cloud, as the shader reads them behind the quantile tables.
    pub meta: Vec<f32>,
    pub texels: Vec<u8>,
}

impl Library {
    /// `STW_CLOUD_LIBRARY`: 1 for the file under `$STW_DATA`, a path for another one, unset or 0 for none.
    pub fn load() -> Option<Library> {
        let set = std::env::var("STW_CLOUD_LIBRARY").unwrap_or_default();
        let file: std::path::PathBuf = match set.as_str() {
            "" | "0" => return None,
            "1" => std::path::PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into())).join("derived/clouds/cumulus-library.bin"),
            path => path.into(),
        };
        let library = std::fs::read(&file).ok().and_then(|b| Self::parse(&b)).unwrap_or_else(|| panic!("no cloud library in {}: build it with clouds/tools/cumulus-les/build.sh", file.display()));
        eprintln!("clouds: simulated library with {} clouds", library.clouds);
        Some(library)
    }

    pub fn parse(b: &[u8]) -> Option<Library> {
        let head = b.get(..32)?;
        let word = |i: usize| pod_read_unaligned::<u32>(&head[8 + 4 * i..12 + 4 * i]);
        let clouds = word(0);
        if &head[..8] != b"STWCLIB1" || !(1..=32).contains(&clouds) || [word(1), word(2), word(3), word(4)] != [AGES, SIDE, SIDE, TALL] {
            return None;
        }
        let at = 32 + 16 * clouds as usize;
        let meta = b.get(32..at)?.chunks_exact(4).map(pod_read_unaligned).collect();
        let texels = b[at..].to_vec();
        (texels.len() == (SIDE * clouds * SIDE * AGES * TALL) as usize).then(|| Library { clouds, voxel_m: f32::from_bits(word(5)), meta, texels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_or_foreign_file_is_refused() {
        let mut b = b"STWCLIB1".to_vec();
        for w in [1u32, AGES, SIDE, SIDE, TALL, 50f32.to_bits()] {
            b.extend(w.to_le_bytes());
        }
        b.extend([0u8; 16]);
        b.resize(b.len() + (SIDE * SIDE * AGES * TALL) as usize, 7);
        let l = Library::parse(&b).expect("valid");
        assert_eq!((l.clouds, l.voxel_m, l.meta.len()), (1, 50.0, 4));
        assert!(Library::parse(&b[..b.len() - 1]).is_none());
        b[0] = b'X';
        assert!(Library::parse(&b).is_none());
    }
}
