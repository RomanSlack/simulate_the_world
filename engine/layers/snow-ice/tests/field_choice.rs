//! ADR 0065: the snow field of an instant is chosen apart from loading it, by the nearest date
//! and never beyond the date tolerance, and its name is the season's cache key. So one instant
//! must always give one field: two equally near ones may not be left to the order in which the
//! disk lists them. Not tested here: that hourly checks cost no stall (needs the running app).
#![allow(unsafe_code)] // set_var: this file holds one test, so nothing else reads the environment

use std::path::Path;
use stw_snow_ice::SnowField;

const TOLERANCE: i64 = 12 * 60;

fn chosen(data: &Path, utc: (i32, u32, u32, u32, u32)) -> Option<(String, i64)> {
    // SAFETY: the only thread of the only test in this binary.
    unsafe { std::env::set_var("STW_DATA", data) };
    SnowField::path_for_instant(utc, TOLERANCE).ok().map(|(p, off)| (p.file_name().unwrap().to_str().unwrap().to_string(), off))
}

#[test]
fn an_instant_has_one_field_within_the_tolerance() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("field-choice");
    let fields = ["20130201T1500", "20130202T0300", "20121231T1800", "20130101T0600", "20120229T1200", "not-a-field"];
    // The same fields made in both orders, for disks that list them as made.
    let dirs = ["a", "b"].map(|d| root.join(d));
    for (n, dir) in dirs.iter().enumerate() {
        for k in 0..fields.len() {
            let name = fields[if n == 0 { k } else { fields.len() - 1 - k }];
            std::fs::create_dir_all(dir.join("derived/snow-ice/field/v1").join(name)).unwrap();
        }
    }
    let is = |utc, want: Option<(&str, i64)>| {
        for d in &dirs {
            assert_eq!(chosen(d, utc), want.map(|(n, o)| (n.to_string(), o)), "{utc:?} in {}", d.display());
        }
    };
    // Flight test 14: the sun across a UTC half-day keeps 20130201T1500 until the next is nearer.
    for h in 3..21 {
        is((2013, 2, 1, h, 0), Some(("20130201T1500", (15 - h as i64) * 60)));
    }
    is((2013, 2, 1, 21, 1), Some(("20130202T0300", 359)));
    // As near to one as to the other: the earlier, on every disk.
    is((2013, 2, 1, 21, 0), Some(("20130201T1500", -360)));
    is((2013, 1, 1, 0, 0), Some(("20121231T1800", -360)));
    // Over the end of a year and a leap day.
    is((2013, 1, 1, 0, 1), Some(("20130101T0600", 359)));
    is((2012, 3, 1, 0, 0), Some(("20120229T1200", -720)));
    // Beyond the tolerance there is none, never another date in silence.
    is((2012, 3, 1, 0, 1), None);
    is((2013, 2, 1, 2, 59), None);
}
