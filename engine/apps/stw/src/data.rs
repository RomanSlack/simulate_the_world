//! What the app does when a layer's data cannot be read: never a picture that looks finished
//! and lacks something without a word (docs/research/data-inputs.md).

use std::fmt::Display;
use std::path::Path;

/// `None` and one warning line when nothing is at `path`: the picture goes on without `lost`.
/// Data that is there but does not open (cut short, still being copied, an old format) is an
/// error. `path` is the folder or first file of the set, `build` says how to get it.
pub fn optional<T, E: Display>(data: Result<T, E>, path: &Path, lost: &str, build: &str) -> Result<Option<T>, String> {
    match data {
        Ok(v) => Ok(Some(v)),
        Err(e) if path.exists() => Err(format!("{e}. The data is incomplete or out of date, and the picture would lack {lost}. Copy it again or rebuild it: {build}")),
        Err(e) => {
            eprintln!("stw: WARNING: the picture lacks {lost}: no {} ({e}). To get it: {build}", path.display());
            Ok(None)
        }
    }
}

/// The built lake month nearest `month` under `root` and how many months off it is. Goes by
/// folder, so a month that is still being copied is chosen, and then fails to open, instead of
/// another month's shoreline taking its place.
pub fn lake_month(root: &Path, month: u32) -> Option<(u32, u32)> {
    let off = |m: u32| m.abs_diff(month).min(12 - m.abs_diff(month));
    (1..=12).filter(|m| root.join(format!("m{m:02}")).is_dir()).map(|m| (m, off(m))).min_by_key(|x| x.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_goes_on_and_cut_short_stops() {
        let dir = std::env::temp_dir().join(format!("stw-data-{}", std::process::id()));
        let read = || optional(std::fs::read_to_string(dir.join("x")), &dir, "rivers", "bake.py");
        assert_eq!(read(), Ok(None));
        std::fs::create_dir_all(dir.join("m01")).unwrap();
        let e = read().unwrap_err();
        assert!(e.contains("lack rivers") && e.contains("bake.py"), "{e}");
        std::fs::write(dir.join("x"), "whole").unwrap();
        assert_eq!(read(), Ok(Some("whole".into())));
        // lakes: m06 has a folder and no files yet
        assert_eq!(lake_month(&dir, 6), Some((1, 5)));
        assert_eq!(lake_month(&dir, 12), Some((1, 1)));
        std::fs::create_dir_all(dir.join("m06")).unwrap();
        assert_eq!(lake_month(&dir, 6), Some((6, 0)));
        // with January, June and October built, nine of twelve month steps keep the raster (ADR 0200)
        std::fs::create_dir_all(dir.join("m10")).unwrap();
        let raster: Vec<u32> = (1..=12).map(|m| lake_month(&dir, m).unwrap().0).collect();
        assert_eq!(raster, [1, 1, 1, 6, 6, 6, 6, 6, 10, 10, 10, 1]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(lake_month(&dir, 6), None);
    }
}
