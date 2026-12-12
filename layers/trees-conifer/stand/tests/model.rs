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
    let t = pass::forms_table(&|_| false, &[], 274.0, false);
    assert!(t.chunks(pass::FORM_STRIDE).all(|f| (0.0..=1.0).contains(&f[0][3])));
    assert!(t.chunks(pass::FORM_STRIDE).filter(|f| f[0][3] > 0.3).count() >= 8);
}

#[test]
fn crown_term_covers_what_the_statistics_say() {
    // Monte Carlo of the crown lattice in a plane (no jitter correlation beyond one cell): the
    // view ellipses of radius rv drawn at density pe per cell cover 1 - gv of the plane, and
    // members only (hash under tm, trees-conifer-0020) the share drawn_share predicts.
    let (c, r) = (0.7f32, 2.5f32);
    // View 35 degrees from the slope normal (a valley view of a mountain face); at more oblique
    // views the ellipse cap (one cell along the view) binds and the drawn cover falls short of
    // 1 - gv (60 degrees: 0.90 drawn for 0.995).
    let f = fractions(c, &MIXED_CONIFER, dir(35.0, 0.0), dir(40.0, 200.0), UP, UP);
    let cell = CROWN_CELL_M;
    let cv = dir(35.0, 0.0).z;
    for occ in [1.0f32, 0.6, 0.3] {
        let (pe, rv, _) = crown_radii(c, r, f.gv, f.kg, cv, dir(40.0, 200.0).z);
        let tm = member_threshold(occ, c, r);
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
                let (keep, member) = (rnd() < pe, rnd() < tm);
                let (x, y) = ((i as f32 + rnd()) * cell, (j as f32 + rnd()) * cell);
                if keep && member {
                    centres.push((x, y));
                }
            }
        }
        let (mut hit, tot) = (0, 20000);
        for _ in 0..tot {
            let (x, y) = (cell * (8.0 + (n as f32 - 16.0) * rnd()), cell * (8.0 + (n as f32 - 16.0) * rnd()));
            if centres.iter().any(|&(cx, cy)| ((x - cx) * cv).powi(2) + (y - cy).powi(2) < rv * rv) {
                hit += 1;
            }
        }
        let cover = hit as f32 / tot as f32;
        let want = drawn_share(pe, rv, cv, tm);
        eprintln!("occ {occ} pe {pe} tm {tm} rv {rv} drawn {cover} want {want}");
        assert!((cover - want).abs() < 0.04, "occ {occ}: {cover} vs {want}");
    }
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

/// trees-conifer-0023: open June communities (steppe, greasewood, valley riparian: median
/// cover 0) keep their table cover; wooded ones and thickets unmix per pixel.
#[test]
fn per_pixel_only_in_wooded_communities() {
    use stw_trees_conifer_stand::pass::per_pixel_community;
    assert!(!per_pixel_community(0.0, false));
    assert!(per_pixel_community(0.9, false));
    assert!(per_pixel_community(0.0, true));
}

/// The blended community word equals the stored cell's at its centre, and blends between
/// neighbours (no hard edges), on the local valley field when present.
#[test]
fn filtered_state_matches_cells_at_centres() {
    use stw_ecology::field::unpack_state;
    let dir = stw_ecology::CommunityField::default_dir().join("valley");
    let Ok(f) = stw_ecology::CommunityField::load(&dir) else {
        eprintln!("skipped: no field at {}", dir.display());
        return;
    };
    let level = 18u8;
    let s = 32 - level as u32;
    let (mut checked, mut mixed) = (0, 0);
    let pages = f.state.get(&level).expect("level 18");
    // Cells of the first few stored pages, on a stride.
    let cells: Vec<(u32, u32, u32)> = pages.keys.iter().take(4).flat_map(|&(fc, pi, pj)| (0..64u32).map(move |k| (fc, pi * 64 + (k * 7) % 64, pj * 64 + (k * 13) % 64))).collect();
    for (fc, ci, cj) in cells {
        let w = f.stored_state(level, fc, ci, cj);
        if unpack_state(w).0 == 1023 {
            continue;
        }
        let i = (ci << s) + (1 << (s - 1));
        let j = (cj << s) + (1 << (s - 1));
        let c = stw_trees_conifer_stand::pass::state_filtered(&f, fc, i, j, level);
        assert_eq!(unpack_state(c).0, unpack_state(w).0, "face {fc} cell {ci} {cj}");
        let e = stw_trees_conifer_stand::pass::state_filtered(&f, fc, i + (1 << (s - 1)), j, level);
        mixed += (unpack_state(e).2 < 255) as u32;
        checked += 1;
    }
    assert!(checked > 0);
    eprintln!("checked {checked} cells, {mixed} blended at their edge");
}

#[test]
fn member_threshold_keeps_the_clump_mean() {
    use stw_trees_conifer_stand::member_threshold;
    for &c in &[0.1f32, 0.4, 0.7, 0.9] {
        let m = -(1.0 - c).ln();
        for &occ in &[0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let t = member_threshold(occ, c, 4.0);
            let cover = 1.0 - (-m * t).exp();
            assert!((cover - occ * c).abs() < 1e-4, "c {c} occ {occ}: {cover} vs {}", occ * c);
        }
    }
    assert_eq!(member_threshold(1.0, 0.5, 2.8), 1.0);
}

#[test]
fn member_crowns_keep_the_blend_mean() {
    // Drawn shares s1 (whole stand) and s (members), the ground from member_ground: the pixel's
    // mean luminance equals the clump blend occ [s1 crown + (1 - s1) ground] + (1 - occ) gap.
    // Where the drawn crowns cover nearly all (s1 0.99: rv 3, cos 0.5) the ground is too small a
    // share and its factor clamps at 4: the mean falls short there (occ 0.9: 0.033 for 0.042).
    let y = |v: [f32; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    let (crown, ground, gap) = ([0.02f32, 0.035, 0.015], [0.06f32, 0.07, 0.05], [0.14f32, 0.15, 0.12]);
    for (pe, rv, cv) in [(0.98f32, 2.5f32, 0.8f32), (0.4, 2.0, 0.8), (0.98, 2.5, 0.6)] {
        let s1 = drawn_share(pe, rv, cv, 1.0);
        for occ in [0.0f32, 0.2, 0.5, 0.9, 1.0] {
            let tm = member_threshold(occ, 0.7, 2.5);
            let s = drawn_share(pe, rv, cv, tm);
            let g = member_ground(occ, s1, s, crown, ground, gap);
            let new = s * y(crown) + (1.0 - s) * y(g);
            let blend = occ * (s1 * y(crown) + (1.0 - s1) * y(ground)) + (1.0 - occ) * y(gap);
            assert!((new - blend).abs() < 1e-5, "pe {pe} cv {cv} occ {occ}: {new} vs {blend}");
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
/// solved for the cell's albedo f a_r + (1 - f) A_c (the cell's f, not the pixel's e, so a
/// crown's existence and size do not change from pixel to pixel). The resolved mean must equal
/// the old split e a_r + (1 - e) A_c over the cell within 1% (the mean of e over a cell is f).
#[test]
fn class1_crowns_over_rock_keep_the_cell_mean() {
    let f = MIXED_CONIFER;
    let rho = crown_reflectance(&f);
    let tau = crown_transmittance(&f);
    let a_c = [0.043, 0.065, 0.026];
    let a_r = [0.24, 0.23, 0.21];
    let lat = 40.65f32.to_radians();
    let z0 = ref_noon_zenith(lat, 173.0);
    let l0 = Vec3::new(z0.sin(), 0.0, z0.cos());
    let r0 = ref_light(z0);
    let rt0 = terrain_term(r0, l0, UP, UP);
    let y = |a: [f32; 3]| 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2];
    let a_rest = rock_stand_albedo(rock_stand_cover(rho, tau, &f, a_c, a_r, lat, 173.0), rho, tau, &f, a_c, a_r, r0, l0, rt0);
    for fr in [0.0f32, 0.2, 0.5, 0.8] {
        let target: [f32; 3] = std::array::from_fn(|ch| fr * a_r[ch] + (1.0 - fr) * a_c[ch]);
        let c = rock_stand_cover(rho, tau, &f, target, a_r, lat, 173.0);
        let new = rock_stand_albedo(c, rho, tau, &f, target, a_r, r0, l0, rt0);
        let old: [f32; 3] = std::array::from_fn(|ch| fr * a_r[ch] + (1.0 - fr) * a_rest[ch]);
        let err = y(new) / y(old) - 1.0;
        eprintln!("f {fr}: cover {c:.3} new {:.4} old {:.4} err {:+.4}", y(new), y(old), err);
        assert!(err.abs() < 0.01, "f {fr}: {err}");
    }
}
/// Crowns stand per horizontal area: on a slope the surface cover keeps the crown count per
/// map-view m2 (-ln(1 - c_s) / cos = -ln(1 - c)), and on level ground it is the cover itself.
#[test]
fn surface_cover_keeps_crowns_per_horizontal_area() {
    use stw_trees_conifer_stand::surface_cover;
    for c in [0.1f32, 0.38, 0.7] {
        assert!((surface_cover(c, 1.0) - c).abs() < 1e-6);
        for deg in [30.0f32, 45.0, 60.0] {
            let cs = deg.to_radians().cos();
            let k = -(1.0 - surface_cover(c, cs)).ln() / cs;
            assert!((k / -(1.0 - c).ln() - 1.0).abs() < 1e-4, "c {c} slope {deg}: {k}");
        }
    }
    // 60 degrees: c 0.38 per map area is 0.21 per surface area
    assert!((surface_cover(0.38, 0.5) - 0.2126).abs() < 1e-3);
}

#[test]
fn spire_crowns_cover_what_drawn_share_says() {
    // trees-conifer-0034: spire silhouettes scaled to the view ellipse's area keep the crown
    // term's cover (drawn_share, lattice-corrected Boolean model), for conifer spires, rounded
    // and mixed crowns, at the view of crown_term_covers_what_the_statistics_say and a steeper
    // face; and the sun's shadow spires likewise. Mapping: the projected up runs along the view
    // axis in the plane (a fall-line view), x across.
    let (c, r) = (0.7f32, 2.5f32);
    let cell = CROWN_CELL_M;
    for (vz, s, occ) in [(35.0f32, 1.0f32, 1.0f32), (35.0, 1.0, 0.5), (35.0, 0.0, 1.0), (35.0, 0.5, 1.0), (60.0, 1.0, 1.0), (20.0, 1.0, 0.6)] {
        let v = dir(vz, 0.0);
        let l = dir(40.0, 200.0);
        // slope normal: tilted toward the camera so the view sits vz from it and the up is
        // in the plane of view and normal
        let n = dir(30.0, 0.0);
        let cv = v.dot(n);
        let f = fractions(c, &MIXED_CONIFER, v, l, n, UP);
        let (pe, rv, _) = crown_radii(c, r, f.gv, f.kg, cv, l.dot(n));
        let tm = member_threshold(occ, c, r);
        let sp = spire_dims(MIXED_CONIFER.r, MIXED_CONIFER.b, s, v.z, rv, cv, cell, SPIRE_REACH_VIEW);
        let mut state = 0x9e37_79b9u32;
        let mut rnd = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32
        };
        let n_c = 64;
        let mut centres = vec![];
        for i in 0..n_c {
            for j in 0..n_c {
                let (keep, member) = (rnd() < pe, rnd() < tm);
                let (x, y) = ((i as f32 + rnd()) * cell, (j as f32 + rnd()) * cell);
                if keep && member {
                    centres.push((x, y));
                }
            }
        }
        let (mut hit, tot) = (0, 20000);
        for _ in 0..tot {
            let (x, y) = (cell * (8.0 + (n_c as f32 - 16.0) * rnd()), cell * (8.0 + (n_c as f32 - 16.0) * rnd()));
            if centres.iter().any(|&(cx, cy)| spire_hit(&sp, y - cy, (x - cx) * cv).is_some()) {
                hit += 1;
            }
        }
        let cover = hit as f32 / tot as f32;
        let want = drawn_share(pe, rv, cv, tm);
        eprintln!("view {vz} s {s} occ {occ}: spire r {:.2} hy {:.2} rv {rv:.2} drawn {cover:.3} want {want:.3}", sp.r, sp.hy);
        assert!((cover - want).abs() < 0.04, "view {vz} s {s}: {cover} vs {want}");
    }
}
