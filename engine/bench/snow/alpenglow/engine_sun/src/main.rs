//! Engine direct-sun colour at low sun (evaluation only, out/snow/alpenglow).
//! Same call as apps/stw/src/engine.rs `ground_irradiance`: stw_atmosphere::sun_irradiance_at
//! with celestial's TOA Rec.709 irradiance, clean-summer params (--stand), nadir sphere at
//! 40.70 N with ground_altitude_m 1300.
use stw_atmosphere::{AtmosphereParams, model::Model, nadir::gaussian_radius_m, sun_irradiance_at};

fn main() {
    let mut p = AtmosphereParams::natural_present_slc_clean_summer();
    let r = (gaussian_radius_m(40.70f64.to_radians()) * 1e-3).round() * 1e3;
    p.bottom_radius_m = (r + p.ground_altitude_m as f64) as f32;
    let toa = stw_celestial::solar::sun_disc().irradiance_1au.map(|x| x as f32);
    println!("{{\"bottom_radius_m\": {}, \"ground_altitude_m\": {}, \"toa_rgb\": {:?}, \"toa_rg\": {}, \"toa_bg\": {}, \"rows\": [",
        p.bottom_radius_m, p.ground_altitude_m, toa, toa[0] / toa[1], toa[2] / toa[1]);
    let m = Model::new(&p);
    let mut first = true;
    // height above the atmosphere's ground: 1 m (what the engine evaluates, 1.3 km) and 1700 m (3.0 km)
    for h in [1.0f64, 1700.0] {
        for el in [0.5f64, 0.7, 1.0, 1.9, 2.0, 4.0, 10.0] {
            let e = el.to_radians();
            let pos = [0.0, 0.0, m.bottom + h];
            let dir = [e.cos(), 0.0, e.sin()];
            let en = sun_irradiance_at(pos, dir, toa, &p);
            let t = stw_atmosphere::transmittance(pos, dir, &p);
            if !first { println!(","); }
            first = false;
            print!("{{\"h_m\": {h}, \"alt_km\": {:.3}, \"el\": {el}, \"e_rgb\": {:?}, \"t\": {:?}, \"rg\": {}, \"bg\": {}}}",
                1.3 + h * 1e-3, en, t, en[0] / en[1], en[2] / en[1]);
        }
    }
    println!("]}}");
}
