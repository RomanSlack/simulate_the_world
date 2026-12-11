//! `stw-celestial`: where the Sun and Moon are, as a pure function of time.
//!
//! Spec: `layers/celestial/README.md` (Outputs). First slice (`celestial-0002`):
//! apparent geocentric Sun and Moon, rotated into the Earth-fixed world frame,
//! plus topocentric direction, azimuth/elevation and lunar phase for any
//! observer. Validated against JPL Horizons (DE441) in `tests/horizons.rs`.
//!
//! All quantities are f64 on the CPU. Directions handed to the GPU are
//! camera-relative unit vectors cast to f32 (0.02 arcsec resolution).

#[allow(clippy::excessive_precision)]
#[rustfmt::skip]
mod cie1931;
pub mod earth;
pub mod moon;
pub mod solar;
#[allow(clippy::excessive_precision)]
#[rustfmt::skip]
mod solar_data;
pub mod spectral;
pub mod stars;
pub mod sun;
pub mod time;
#[allow(clippy::approx_constant, clippy::excessive_precision)]
#[rustfmt::skip]
mod vsop87_earth;

use glam::{DMat3, DVec3};
use stw_planet_shape::{enu_basis, normal_from_geodetic};

pub use solar::{sun_disc_radiance, sun_spectral_irradiance};
pub use time::{EarthOrientation, Tt};

/// Astronomical unit in metres (IAU 2012 Resolution B2).
pub const AU_M: f64 = 149_597_870_700.0;
/// Nominal solar radius in metres (IAU 2015 Resolution B3).
pub const SUN_RADIUS_M: f64 = 695_700_000.0;
/// Mean lunar radius in metres (IAU WGCCRE 2015 report).
pub const MOON_RADIUS_M: f64 = 1_737_400.0;

/// One body's apparent geocentric place at an instant.
#[derive(Clone, Copy, Debug)]
pub struct BodyState {
    /// Apparent right ascension and declination (radians), true equator and
    /// equinox of date, airless.
    pub ra: f64,
    pub dec: f64,
    /// Geocentric distance between centres (metres).
    pub distance_m: f64,
    /// Apparent geocentric position in the Earth-fixed world frame (metres).
    /// The direction from any point `p` is `(pos_ecef - p).normalize()`, which
    /// carries topocentric parallax exactly (up to 57 arcmin for the Moon).
    pub pos_ecef: DVec3,
}

/// Sun and Moon at one instant. Cheap to compute (microseconds); build one per
/// frame from the frame's time.
#[derive(Clone, Copy, Debug)]
pub struct SkyState {
    pub t: Tt,
    pub earth_orientation: EarthOrientation,
    /// Greenwich apparent sidereal time (radians).
    pub gast: f64,
    pub sun: BodyState,
    pub moon: BodyState,
    /// Sun irradiance at the top of the atmosphere per linear Rec.709 channel
    /// (W m^-2), at the geocentric distance (TSIS-1 HSRS, `solar`). Using the
    /// geocentric rather than the observer's distance is off by at most 0.009%.
    pub sun_irradiance_toa: [f32; 3],
    /// Rotation from ICRS (catalogue directions) to the Earth-fixed world
    /// frame: IAU 2006 precession, IAU 1980 nutation, GAST (frame bias and
    /// polar motion ignored, both under 0.5 arcsec). See `star_dir_ecef`.
    pub icrs_to_ecef: DMat3,
    /// Earth's heliocentric velocity over c in the world frame (annual
    /// aberration, up to 20.5 arcsec; first order).
    pub aberration_ecef: DVec3,
}

impl SkyState {
    pub fn compute(t: Tt, eo: EarthOrientation) -> Self {
        let (dpsi, deps) = earth::nutation(t);
        let eps = earth::mean_obliquity(t) + deps;
        let gast = earth::gast(t, eo, dpsi, eps);
        let eps_mean = earth::mean_obliquity(t);
        let rot_gast = DMat3::from_rotation_z(-gast);
        let icrs_to_ecef = rot_gast * stars::icrs_to_tod(t.centuries(), dpsi, eps_mean, eps);
        let aberration_ecef = rot_gast * earth_velocity_tod(t, eps) / C_AU_PER_DAY;

        let body = |lon: f64, lat: f64, dist: f64| {
            let (ra, dec) = earth::ecliptic_to_equatorial(lon, lat, eps);
            let pos_ecef = earth::tod_to_ecef(earth::radec_to_unit(ra, dec) * dist, gast);
            BodyState {
                ra,
                dec,
                distance_m: dist,
                pos_ecef,
            }
        };

        let (slon, slat, sr) = sun::sun_apparent_ecliptic(t, dpsi);
        let (mlon, mlat, mdist) = moon::moon_geocentric(t);
        SkyState {
            t,
            earth_orientation: eo,
            gast,
            sun: body(slon, slat, sr * AU_M),
            moon: body(mlon + dpsi, mlat, mdist),
            sun_irradiance_toa: solar::sun_disc().irradiance_at(sr * AU_M).map(|e| e as f32),
            icrs_to_ecef,
            aberration_ecef,
        }
    }

    /// Apparent direction in the world frame of a star with ICRS unit vector
    /// `icrs` (already propagated to the epoch): precession, nutation, Earth
    /// rotation and annual aberration. Stellar parallax (under 0.8 arcsec) is
    /// ignored.
    pub fn star_dir_ecef(&self, icrs: DVec3) -> DVec3 {
        (self.icrs_to_ecef * icrs + self.aberration_ecef).normalize()
    }

    /// Total (all wavelengths) solar irradiance at the top of the atmosphere
    /// at the geocentric distance (W m^-2).
    pub fn sun_total_irradiance(&self) -> f64 {
        solar::sun_total_irradiance_1au() * (AU_M / self.sun.distance_m).powi(2)
    }

    /// Unit direction from a world position (ECEF metres) to the Sun's centre.
    pub fn sun_dir_from(&self, p: DVec3) -> DVec3 {
        (self.sun.pos_ecef - p).normalize()
    }

    /// Unit direction from a world position (ECEF metres) to the Moon's centre.
    pub fn moon_dir_from(&self, p: DVec3) -> DVec3 {
        (self.moon.pos_ecef - p).normalize()
    }

    /// Angular radius of the Sun's disc seen from `p` (radians).
    pub fn sun_angular_radius(&self, p: DVec3) -> f64 {
        (SUN_RADIUS_M / (self.sun.pos_ecef - p).length()).asin()
    }

    /// Angular radius of the Moon's disc seen from `p` (radians).
    pub fn moon_angular_radius(&self, p: DVec3) -> f64 {
        (MOON_RADIUS_M / (self.moon.pos_ecef - p).length()).asin()
    }

    /// Lunar phase seen from `p`: (phase angle Sun-Moon-observer in radians,
    /// illuminated fraction of the disc 0..1).
    pub fn moon_phase(&self, p: DVec3) -> (f64, f64) {
        let to_sun = (self.sun.pos_ecef - self.moon.pos_ecef).normalize();
        let to_obs = (p - self.moon.pos_ecef).normalize();
        let i = to_sun.dot(to_obs).clamp(-1.0, 1.0).acos();
        (i, 0.5 * (1.0 + i.cos()))
    }
}

/// Azimuth (radians, from north through east, 0..2 pi) and elevation
/// (radians, above the plane normal to the geodetic up) of `target` seen from
/// an observer at geodetic latitude/longitude (radians) and world position
/// `observer` (ECEF metres). Geometric: no refraction.
pub fn az_el(lat: f64, lon: f64, observer: DVec3, target: DVec3) -> (f64, f64) {
    let enu = enu_basis(normal_from_geodetic(lat, lon)).transpose() * (target - observer);
    let az = enu.x.atan2(enu.y).rem_euclid(std::f64::consts::TAU);
    let el = enu.z.atan2(enu.x.hypot(enu.y));
    (az, el)
}

/// Speed of light in au per day.
const C_AU_PER_DAY: f64 = 86_400.0 * 299_792_458.0 / AU_M;

/// Earth's heliocentric velocity (au/day) in the true equator and equinox of
/// date, by central difference of VSOP87D over +/- 0.5 day (the barycentric
/// correction, about 0.01 km/s, is ignored: under 0.01 arcsec).
fn earth_velocity_tod(t: Tt, eps_true: f64) -> DVec3 {
    let h = 0.5;
    let pos = |dt_days: f64| {
        let ti = Tt(t.0 + (dt_days * 86_400e6) as i64);
        let (l, b, r) = sun::earth_heliocentric(ti);
        DVec3::new(r * b.cos() * l.cos(), r * b.cos() * l.sin(), r * b.sin())
    };
    let v_ecl = (pos(h) - pos(-h)) / (2.0 * h);
    // Ecliptic of date to equator of date: rotate by -eps about x (passive R1(-eps)).
    DMat3::from_rotation_x(eps_true) * v_ecl
}
