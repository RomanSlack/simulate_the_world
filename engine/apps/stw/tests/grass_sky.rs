//! Beside a grass blade light.sky_vis (`skf` in the resolve) was traced from the blade's depth
//! quad and means nothing for what stands behind it. The resolve replaces it by `gsky` there, for
//! the canopy and for the steppe's plants alike: with `skf` left in the plants' line, bushes seen
//! through gaps in the grass turned into black arcs and boxes (valley-trees, 2026-12-25).
//! Reads the shader's text, no GPU.

#[test]
fn canopy_and_plants_take_the_same_sky() {
    let src = include_str!("../shaders/app.slang");
    let from = src.find("float3 gsky = by_blade").expect("the resolve's gsky line is gone: update this test with it");
    let len = src[from..].find("f = lerp(f, g, grass_cov);").expect("the resolve's canopy blend is gone: update this test with it");
    let code: Vec<&str> = src[from..from + len].lines().map(|l| l.split("//").next().unwrap()).collect();
    assert!(code[0].contains(": skf;"), "gsky falls back to skf away from blades: {}", code[0]);
    let sky: Vec<&&str> = code[1..].iter().filter(|l| l.contains("slope_sky(")).collect();
    assert_eq!(sky.len(), 2, "one line for the canopy, one for the plants: {sky:?}");
    for l in code[1..].iter() {
        assert!(!l.contains("skf"), "sky light past `gsky`: {l}");
    }
    assert!(sky.iter().all(|l| l.contains("* gsky")), "{sky:?}");
}
