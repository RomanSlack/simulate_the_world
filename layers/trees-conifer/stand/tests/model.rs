//! The stand model's physics checks (CPU twin of shaders/stand.slang).
use glam::Vec3;
use stw_trees_conifer_stand::*;

fn dir(zenith_deg: f32, azimuth_deg: f32) -> Vec3 {
    let (z, a) = (zenith_deg.to_radians(), azimuth_deg.to_radians());
    Vec3::new(z.sin() * a.sin(), z.sin() * a.cos(), z.cos())
}

const UP: Vec3 = Vec3::Z;

/// Reference sun zenith of the June set (window centre day 173) at the Valley View (40.7 N).
fn z0_deg() -> f32 {
    ref_noon_zenith(40.7f32.to_radians(), 173.0).to_degrees()
}

#[test]
fn no_cover_is_bare_ground() {
    let f = fractions(0.0, &SPRUCE_FIR, dir(60.0, 0.0), dir(30.0, 200.0), UP, UP);
    assert_eq!((f.gv, f.kg, f.kc_dir, f.kc_sky, f.dg), (1.0, 1.0, 0.0, 0.0, 1.0));
}

#[test]
fn nadir_gap_is_one_minus_cover() {
    // Boolean model: from straight above, the visible ground is 1 - cover.
    for c in [0.1f32, 0.4, 0.8] {
        let f = fractions(c, &MIXED_CONIFER, UP, dir(30.0, 180.0), UP, UP);
        assert!((f.gv - (1.0 - c)).abs() < 1e-4, "{c}: {}", f.gv);
    }
}

#[test]
fn ground_hides_toward_the_horizon_and_hotspot_shows_all_of_it_lit() {
    let c = 0.5;
    let sun = dir(40.0, 180.0);
    let mut last = 1.0;
    for z in [0.0f32, 30.0, 60.0, 80.0] {
        let f = fractions(c, &SPRUCE_FIR, dir(z, 0.0), sun, UP, UP);
        assert!(f.gv <= last + 1e-6, "gv rises at {z}");
        assert!(f.kg <= f.gv + 1e-6);
        last = f.gv;
    }
    // Sun behind the camera: every visible ground point is sunlit (shadow hiding).
    let f = fractions(c, &SPRUCE_FIR, sun, sun, UP, UP);
    assert!((f.kg - f.gv).abs() < 1e-3, "{} {}", f.kg, f.gv);
    // Sun in front: shadows are seen.
    let g = fractions(c, &SPRUCE_FIR, dir(40.0, 0.0), sun, UP, UP);
    assert!(g.kg < 0.6 * g.gv, "{} {}", g.kg, g.gv);
    // Crowns too: lit crown term is largest at the hotspot.
    assert!(f.kc_dir > g.kc_dir);
}

#[test]
fn reference_geometry_returns_the_measured_albedo() {
    // Rule 4: at the albedo's own geometry (nadir view, reference sun, reference light) the
    // stand returns the measured albedo for every cover and clump state mean (the
    // reference is level ground: terrain's albedo has no slope term).
    let r0 = ref_light(z0_deg().to_radians());
    let z0 = z0_deg();
    // Covers and green albedos of the AOI's communities (terrain-0011 community fits:
    // sagebrush steppe 0.103, oak 0.119, aspen 0.064, mixed conifer 0.023).
    for (c, a) in [(0.05f32, 0.103f32), (0.38, 0.119), (0.62, 0.064), (0.39, 0.023), (0.85, 0.05)] {
        let l0 = dir(z0, 180.0);
        let occ = clump_occupancy(c);
        let (rho, tau) = (crown_reflectance(&SPRUCE_FIR)[1], crown_transmittance(&SPRUCE_FIR)[1]);
        let (l, rg, clamped) = stand_radiance(a, rho, tau, c, occ, &SPRUCE_FIR, UP, l0, UP, UP, r0, l0);
        let want = a * terrain_term(r0, l0, UP, UP);
        eprintln!("c {c} a {a}: l {l} want {want} ground {rg} clamped {clamped}");
        assert!((l - want).abs() <= 1e-5 * want, "c {c}: {l} vs {want}");
    }
}

#[test]
fn clumps_and_gaps_average_to_the_albedo() {
    // The clump pattern redistributes light, not adds it: membership 1 (clump) and 0 (gap)
    // weighted by the area-mean occupancy give back the albedo at the reference geometry.
    let r0 = ref_light(z0_deg().to_radians());
    let l0 = dir(z0_deg(), 180.0);
    for (c, a) in [(0.38f32, 0.119f32), (0.62, 0.064), (0.39, 0.023)] {
        let phi = clump_occupancy(c);
        let (rho, tau) = (crown_reflectance(&MIXED_CONIFER)[1], crown_transmittance(&MIXED_CONIFER)[1]);
        let run = |occ| stand_radiance(a, rho, tau, c, occ, &MIXED_CONIFER, UP, l0, UP, UP, r0, l0).0;
        let (clump, gap) = (run(1.0), run(0.0));
        let mean = phi * clump + (1.0 - phi) * gap;
        let want = a * terrain_term(r0, l0, UP, UP);
        eprintln!("c {c} a {a}: clump {clump} gap {gap} mean {mean} want {want}");
        assert!((mean - want).abs() <= 1e-4 * want, "c {c}: {mean} vs {want}");
        assert!(clump < gap);
    }
}

#[test]
fn clumps_show_the_hotspot_around_the_terrain_mean() {
    // Hotspot (shadow hiding) vs forward scatter at the same phase-free geometry: the camera
    // 70 degrees from the zenith, sun 40 degrees from the zenith, behind or in front.
    let lt = Light { s: 1.0, k: 0.2, vis: 1.0 };
    let (c, a) = (0.6, 0.08);
    let (rho, tau) = (crown_reflectance(&MIXED_CONIFER)[1], crown_transmittance(&MIXED_CONIFER)[1]);
    let l0 = dir(z0_deg(), 180.0);
    let v = dir(70.0, 0.0);
    let run = |occ, az| stand_radiance(a, rho, tau, c, occ, &MIXED_CONIFER, v, dir(40.0, az), UP, UP, lt, l0).0;
    // Inside a clump (membership 1) the hotspot is strong; the clump-pattern mean is the bare
    // terrain's at every geometry (rule 4 at the current view: the terrain has no hotspot).
    let (back, front) = (run(1.0, 0.0), run(1.0, 180.0));
    let (back_m, front_m) = (run(clump_occupancy(c), 0.0), run(clump_occupancy(c), 180.0));
    eprintln!("clump back {back} front {front}; mean back {back_m} front {front_m}");
    assert!(back > 1.5 * front, "{back} vs {front}");
    let terrain = |az| a * terrain_term(lt, dir(40.0, az), UP, UP);
    assert!((back_m / terrain(0.0) - 1.0).abs() < 1e-4 && (front_m / terrain(180.0) - 1.0).abs() < 1e-4);
    // On flat ground at the reference geometry the ground between dark crowns is brighter
    // than the stand mean.
    let (_, rg_flat, _) = stand_radiance(a, rho, tau, c, clump_occupancy(c), &MIXED_CONIFER, UP, l0, UP, UP, ref_light(z0_deg().to_radians()), l0);
    assert!(rg_flat > a, "{rg_flat}");
}

#[test]
fn crown_body_reflectance_is_dark_and_green() {
    let r = crown_reflectance(&SPRUCE_FIR);
    assert!(r[1] > r[0] && r[0] > r[2]);
    // PROSPECT-D needles: crown body green 0.064 (closed crowns read dark).
    assert!(r[1] < 0.08, "{r:?}");
    let b = crown_reflectance(&ASPEN);
    assert!(b[1] > r[1]);
}

#[test]
fn forms_from_community_names() {
    assert_eq!(form_of("Rocky Mountain Subalpine Dry-Mesic Spruce-Fir Forest and Woodland").0, SPRUCE_FIR);
    assert_eq!(form_of("Inter-Mountain Basins Aspen-Mixed Conifer Forest and Woodland").0, ASPEN_CONIFER);
    assert_eq!(form_of("Rocky Mountain Gambel Oak-Mixed Montane Shrubland").0, OAK);
    assert!(form_of("Rocky Mountain Bigtooth Maple Ravine Woodland").1);
    // Every vegetated community of the table gets a form and a cover in [0, 1].
    let t = pass::forms_table(&|_| false, &[], 274.0);
    assert!(t.chunks(pass::FORM_STRIDE).all(|f| (0.0..=1.0).contains(&f[0][3])));
    assert!(t.chunks(pass::FORM_STRIDE).filter(|f| f[0][3] > 0.3).count() >= 8);
}

#[test]
fn crown_term_covers_what_the_statistics_say() {
    // Monte Carlo of the crown lattice in a plane (no jitter correlation beyond one cell): the
    // view ellipses of radius rv drawn at density pe per cell cover 1 - gv of the plane.
    let (c, r) = (0.7f32, 2.5f32);
    // View 35 degrees from the slope normal (a valley view of a mountain face); at more oblique
    // views the ellipse cap (one cell along the view) binds and the drawn cover falls short of
    // 1 - gv (60 degrees: 0.90 drawn for 0.995).
    let f = fractions(c, &MIXED_CONIFER, dir(35.0, 0.0), dir(40.0, 200.0), UP, UP);
    let (pe, rv, _) = crown_radii(c, r, f.gv, f.kg, dir(35.0, 0.0).z, dir(40.0, 200.0).z);
    let cell = CROWN_CELL_M;
    let cv = dir(35.0, 0.0).z;
    let mut state = 0x1234_5678u32;
    let mut rnd = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    let n = 64;
    let mut centres = vec![];
    for i in 0..n {
        for j in 0..n {
            if rnd() < pe {
                centres.push(((i as f32 + rnd()) * cell, (j as f32 + rnd()) * cell));
            }
        }
    }
    let (mut hit, mut tot) = (0, 0);
    for k in 0..20000 {
        let (x, y) = (cell * (8.0 + (n as f32 - 16.0) * rnd()), cell * (8.0 + (n as f32 - 16.0) * rnd()));
        let _ = k;
        tot += 1;
        if centres.iter().any(|&(cx, cy)| ((x - cx) * cv).powi(2) + (y - cy).powi(2) < rv * rv) {
            hit += 1;
        }
    }
    let cover = hit as f32 / tot as f32;
    eprintln!("pe {pe} rv {rv} drawn {cover} want {}", 1.0 - f.gv);
    assert!((cover - (1.0 - f.gv)).abs() < 0.04, "{cover} vs {}", 1.0 - f.gv);
}

#[test]
fn reference_zenith_follows_the_albedo_set() {
    // Noon zenith at 40.7 N: June set (day 173) about 17.3 degrees, fall set (day 274) about 44.
    let lat = 40.7f32.to_radians();
    let (june, fall) = (ref_noon_zenith(lat, 173.0).to_degrees(), ref_noon_zenith(lat, 274.0).to_degrees());
    assert!((june - 17.3).abs() < 1.0, "{june}");
    assert!((fall - 44.5).abs() < 1.5, "{fall}");
}

#[test]
fn crown_transmission_lights_the_shaded_side_only() {
    // Crown transmittance: positive, below a needle's own t, greenest in green.
    let tau = crown_transmittance(&MIXED_CONIFER);
    eprintln!("crown transmittance {tau:?}");
    for (t, lt) in tau.iter().zip(MIXED_CONIFER.leaf_t) {
        assert!(*t > 0.0 && *t < lt, "{t}");
    }
    assert!(tau[1] > tau[0] && tau[1] > tau[2]);
    // Seen against the sun (view opposite the sun's azimuth, sun 30 deg up) the transmitted
    // term is a large part of the direct one; seen with the sun behind the viewer it vanishes.
    let f = |az: f32| fractions(0.5, &MIXED_CONIFER, dir(40.0, 0.0), dir(60.0, az), UP, UP);
    let (back, against) = (f(0.0), f(180.0));
    eprintln!("hotspot kc_dir {} kc_tr {}; backlit kc_dir {} kc_tr {}", back.kc_dir, back.kc_tr, against.kc_dir, against.kc_tr);
    assert!(back.kc_tr < 0.1 * back.kc_dir);
    assert!(against.kc_tr > against.kc_dir);
}

#[test]
fn aspect_term_averages_to_zero_over_aspects() {
    // East-up-north frame: south is -Y. A 30 degree slope at every aspect.
    let south = -Vec3::Y;
    let lat = 40.7f32.to_radians();
    let ins: Vec<f32> = (0..360).map(|az| aspect_insolation(dir(30.0, az as f32), south, lat)).collect();
    let mean = ins.iter().sum::<f32>() / ins.len() as f32;
    assert!(mean.abs() < 1e-4, "{mean}");
    let north = aspect_insolation(dir(30.0, 0.0), south, lat);
    assert!((north + 0.43).abs() < 0.01, "{north}");
    assert_eq!(aspect_insolation(UP, south, lat), 0.0);
}

#[test]
fn within_cell_aspect_is_zero_mean_on_a_north_face() {
    // A 30 degree north face (the cell's plane) carrying ribs: facets tilted +-15 degrees east
    // and west of it. The whole-face term is strongly negative (denser stands); the within-cell
    // term averages to zero over the ribs and is zero on the plain face (rule 4: the 30 m June
    // albedo already shows the face's density).
    let south = -Vec3::Y;
    let lat = 40.7f32.to_radians();
    let n30 = dir(30.0, 0.0);
    assert!(aspect_insolation(n30, south, lat) < -0.4);
    assert_eq!(aspect_within(n30, n30, south, lat), 0.0);
    let ribs: Vec<f32> = [-15.0f32, 15.0].iter().map(|da| aspect_within(dir(30.0, *da), n30, south, lat)).collect();
    // Second order only: unit rib normals average to (1 - cos 15) shorter than the plane's,
    // 3% of the whole-face term.
    let mean = ribs.iter().sum::<f32>() / 2.0;
    assert!(mean.abs() < 0.02, "{mean}");
    assert!(ribs[0].abs() < 0.02 && ribs[1].abs() < 0.02, "{ribs:?}");
}

/// June medians from terrain-0017's table (`$STW_DATA/derived/terrain/albedo/v3-june/index.json`,
/// `metrics.community_june_hls`): Gambel oak shrubland (2), patchy oak (8), bigtooth maple (3),
/// mesic mixed conifer (7).
const JUNE_ROWS: [(&str, f32, [f32; 3]); 4] = [
    ("Rocky Mountain Gambel Oak-Mixed Montane Shrubland", 0.35, [0.1203, 0.1031, 0.0622]),
    ("Rocky Mountain Gambel Oak-Mixed Montane Shrubland-Patchy", 0.625, [0.0714, 0.0761, 0.0391]),
    ("Rocky Mountain Bigtooth Maple Ravine Woodland", 0.783, [0.0390, 0.0600, 0.0260]),
    ("Southern Rocky Mountain Mesic Montane Mixed Conifer Forest", 0.75, [0.0320, 0.0460, 0.0190]),
];

/// Crowns as the forms table makes them: anchored on mesic conifer (needles) or maple.
fn crowns_of(f: &Form) -> [f32; 3] {
    let (a, ndvi) = if is_needle(f) { (JUNE_ROWS[3].2, JUNE_ROWS[3].1) } else { (JUNE_ROWS[2].2, JUNE_ROWS[2].1) };
    anchored_crowns(a, cover_from_ndvi(ndvi), f, 173.0)
}

fn check_gap(name: &str, ndvi: f32, a: [f32; 3]) -> f32 {
    let (f, _) = form_of(name);
    let rho = if cover_from_ndvi(ndvi) >= CLOSED_COVER { anchored_crowns(a, cover_from_ndvi(ndvi), &f, 173.0) } else { crowns_of(&f) };
    let c = unmix_cover(a, rho, &f, 173.0);
    let (gap, clamped) = reference_gap_with(a, rho, c, &f, TABLE_LAT_DEG.to_radians(), 173.0);
    eprintln!("{name}: ndvi {ndvi} cover {c:.2} (ndvi-linear {:.2}) gap {gap:?}", cover_from_ndvi(ndvi));
    assert!(c == 0.0 || (!clamped && gap_plausible(gap)), "{name}: cover {c} leaves gap {gap:?} (clamped {clamped}) outside {GAP_RANGE:?}");
    c
}

#[test]
fn solved_gaps_stay_plausible_for_the_june_communities() {
    let c: Vec<f32> = JUNE_ROWS.iter().map(|(n, v, a)| check_gap(n, *v, *a)).collect();
    // Oak shrubland is open, patchy oak and maple denser; covers rank as NDVI does.
    assert!(c[0] < 0.25 && c[1] > c[0] && c[2] > c[1], "{c:?}");
    // The old cover with leaf-optics crowns made cream gaps on oak (gallery 1025).
    let (f, _) = form_of(JUNE_ROWS[0].0);
    let (gap, _) = reference_gap(JUNE_ROWS[0].2, 0.38, &f, TABLE_LAT_DEG.to_radians(), 173.0);
    assert!(gap[0] > 0.18, "{gap:?}");
}

#[test]
fn solved_gaps_stay_plausible_over_the_whole_june_table() {
    let dir = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
    let path = format!("{dir}/derived/terrain/albedo/v3-june/index.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("SKIPPED: {path} missing (the fixed rows above still ran)");
        return;
    };
    let idx: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut n = 0;
    for r in idx["metrics"]["community_june_hls"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        if name == "water" {
            continue;
        }
        let a = std::array::from_fn(|c| r["median_rgb"][c].as_f64().unwrap() as f32);
        check_gap(name, r["ndvi_p10_p50_p90"][1].as_f64().unwrap() as f32, a);
        n += 1;
    }
    assert!(n > 20);
}

#[test]
fn community_crowns_and_pixel_cover_invert_the_reference() {
    let (needle, broad) = (crowns_of(&form_of(JUNE_ROWS[3].0).0), crowns_of(&form_of(JUNE_ROWS[2].0).0));
    eprintln!("crowns needle {needle:?} g/r {:.2}; broadleaf {broad:?} g/r {:.2}", needle[1] / needle[0], broad[1] / broad[0]);
    // Closed maple reads lighter and yellower than closed conifer (June g/r 1.54 vs 1.44).
    let (am, ac) = (reference_albedo(0.9, broad, &form_of(JUNE_ROWS[2].0).0, 173.0), reference_albedo(0.9, needle, &form_of(JUNE_ROWS[3].0).0, 173.0));
    assert!(am[1] > ac[1] && am[1] / am[0] > ac[1] / ac[0], "{am:?} {ac:?}");
    for (name, _, a) in JUNE_ROWS {
        let (f, _) = form_of(name);
        let rho = crowns_of(&f);
        let c = unmix_cover(a, rho, &f, 173.0);
        let t = cover_table(rho, &f, 173.0);
        // The community median unmixes back to its own cover.
        let cp = pixel_cover(a, &t);
        eprintln!("{name}: cover {c:.3} pixel {cp:.3}");
        // Within 0.06: near closure the gap-ratio and albedo-ratio inversions part slightly.
        assert!((cp - c).abs() < 0.06 || c < 0.05, "{name}: {cp} vs {c}");
        // A pixel brighter than the matrix has no stand; a darker one more.
        assert_eq!(pixel_cover(OPEN_MATRIX_RGB.map(|m| 1.2 * m), &t), 0.0);
        if c > 0.05 {
            assert!(pixel_cover(a.map(|x| 0.8 * x), &t) > cp || cp >= MAX_JUNE_COVER - 1e-3);
        }
    }
}

/// trees-conifer-0024: on rest class 1 cells the stand's crowns over rock ground average to
/// geology's conifer canopy member (0.043/0.065/0.026, rock1 a9a5db1) on the table luminance,
/// and darker canopy needs more cover.
#[test]
fn stand_on_rock_reproduces_the_canopy_member() {
    let f = MIXED_CONIFER;
    let rho = crown_reflectance(&f);
    let tau = crown_transmittance(&f);
    let a_c = [0.043, 0.065, 0.026];
    let a_r = [0.24, 0.23, 0.21];
    let lat = 40.65f32.to_radians();
    let c = rock_stand_cover(rho, tau, &f, a_c, a_r, lat, 173.0);
    let z0 = ref_noon_zenith(lat, 173.0);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let r0 = ref_light(z0);
    let rt0 = terrain_term(r0, l0, UP, UP);
    let a = rock_stand_albedo(c, rho, tau, &f, a_c, a_r, r0, l0, rt0);
    let y = |a: [f32; 3]| a[0] / OPEN_MATRIX_RGB[0] + a[1] / OPEN_MATRIX_RGB[1];
    eprintln!("cover {c:.3} albedo {a:?} vs {a_c:?}");
    assert!(c > 0.0 && c < MAX_JUNE_COVER);
    assert!((y(a) / y(a_c) - 1.0).abs() < 0.02, "{a:?} vs {a_c:?}");
    let darker = rock_stand_cover(rho, tau, &f, [0.035, 0.055, 0.022], a_r, lat, 173.0);
    assert!(darker > c);
}

/// ADR 0025 amendment (class 1): the crowns stand over rock filling each pixel, at the cover
/// solved for the pixel's whole albedo e a_r + (1 - e) A_c. Over a cell the mean must stay the
/// old split within 1%, with binary rock masks and with half the pixels at mixed e (mask edges
/// under the footprint). A fixed (1 - e) c_r per pixel fails the mixed case (-5.8% at f 0.2):
/// the crowns' albedo is not linear in cover.
#[test]
fn class1_crowns_over_rock_keep_the_cell_mean() {
    let f = MIXED_CONIFER;
    let rho = crown_reflectance(&f);
    let tau = crown_transmittance(&f);
    let a_c = [0.043, 0.065, 0.026];
    let a_r = [0.24, 0.23, 0.21];
    let lat = 40.65f32.to_radians();
    let c_r = rock_stand_cover(rho, tau, &f, a_c, a_r, lat, 173.0);
    let z0 = ref_noon_zenith(lat, 173.0);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let r0 = ref_light(z0);
    let rt0 = terrain_term(r0, l0, UP, UP);
    let alb = |c: f32| rock_stand_albedo(c, rho, tau, &f, a_c, a_r, r0, l0, rt0);
    let alb_t = |c: f32, t: [f32; 3]| rock_stand_albedo(c, rho, tau, &f, t, a_r, r0, l0, rt0);
    let y = |a: [f32; 3]| 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2];
    let a_rest = alb(c_r);
    for fr in [0.2f32, 0.5, 0.8] {
        for mixed in [0.0f32, 0.5] {
            // 1000 pixels: a share `mixed` at e spread evenly over (0, 1) with mean fr, the rest
            // binary (rock with probability fr).
            let n = 1000;
            let (mut sum, mut esum) = ([0.0f32; 3], 0.0f32);
            for k in 0..n {
                let u = (k as f32 + 0.5) / n as f32;
                let e = if u < mixed { (2.0 * fr * (k as f32 + 0.5) / (mixed * n as f32)).min(1.0) } else if (u - mixed) / (1.0 - mixed) < fr { 1.0 } else { 0.0 };
                let target: [f32; 3] = std::array::from_fn(|ch| e * a_r[ch] + (1.0 - e) * a_c[ch]);
                let a = alb_t(rock_stand_cover(rho, tau, &f, target, a_r, lat, 173.0), target);
                for ch in 0..3 {
                    sum[ch] += a[ch];
                }
                esum += e;
            }
            let e = esum / n as f32;
            let new = sum.map(|s| s / n as f32);
            let old: [f32; 3] = std::array::from_fn(|ch| e * a_r[ch] + (1.0 - e) * a_rest[ch]);
            let err = y(new) / y(old) - 1.0;
            eprintln!("f {fr} (e {e:.3}) mixed {mixed}: new {:.4} old {:.4} err {:+.4}", y(new), y(old), err);
            assert!(err.abs() < 0.01, "f {fr} mixed {mixed}: {err}");
        }
    }
}
