//! One row of measured numbers per rock formation (ADR 0253): what the rock material, talus and
//! the far colour read. Sources: `docs/research/rocks/<subject>.md`.
//! Only `std`, so that `src/forms/<subject>.rs` can be tested with plain rustc.

/// 10th percentile, median and 90th percentile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub lo: f32,
    pub mid: f32,
    pub hi: f32,
}

pub const fn range(lo: f32, mid: f32, hi: f32) -> Range {
    Range { lo, mid, hi }
}

/// One set of joints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointSet {
    /// Distance between neighbouring joints of the set (m).
    pub spacing: Range,
    /// Direction the planes dip toward (degrees from north) and dip (degrees from level).
    pub dip_az: f32,
    pub dip: f32,
    /// Opening at the weathered surface (m).
    pub open: Range,
}

/// Stones in a finer matrix: tillite, conglomerate beds, till, fan and shore gravel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clasts {
    /// Area share of clasts on a clean face, in [0, 1].
    pub cover: f32,
    /// Long axis (m).
    pub size: Range,
    /// Mean Krumbein roundness, 0 angular to 1 round.
    pub round: f32,
    /// Area mean colour of the clasts (linear Rec.709).
    pub rgb: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Formation {
    pub name: &'static str,
    /// Lithology class (index of `LITHOLOGY`) whose behaviour it falls back to.
    pub class: u8,
    /// Bed thickness (m); `None` where there is no bedding.
    pub beds: Option<Range>,
    /// Attitude of the beds near Mount Olympus: dip and dip azimuth (degrees).
    pub bed_dip: Option<(f32, f32)>,
    /// The two main joint sets besides bedding, the more regular first; `None` in loose ground.
    pub joints: [Option<JointSet>; 2],
    /// Fallen block: long axis (m), and middle and short axis over the long one.
    pub block: Range,
    pub block_ratio: [f32; 2],
    /// Mean Krumbein roundness of a fallen block, 0 angular to 1 round.
    pub block_round: f32,
    /// Linear Rec.709 reflectance of a fresh break, of the common weathered face, and of the
    /// iron-stained face.
    pub fresh: [f32; 3],
    pub weathered: [f32; 3],
    pub stained: [f32; 3],
    /// Area shares of a natural face in [0, 1]: fresh, iron-stained, desert varnish, dark crustose
    /// lichen, yellow-green foliose lichen. The rest is `weathered`.
    pub share: Shares,
    pub clasts: Option<Clasts>,
    /// RMS height (m) of a natural joint or bed face about its own plane, over 1 m.
    pub rough: Range,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shares {
    pub fresh: f32,
    pub stained: f32,
    pub varnish: f32,
    pub lichen_dark: f32,
    pub lichen_green: f32,
}

/// `docs/research/measured-optics.md`: `desert_varnish`, `lichen_dark`, `lichen_yellowgreen`.
pub const VARNISH: [f32; 3] = [0.072, 0.061, 0.051];
pub const LICHEN_DARK: [f32; 3] = [0.128, 0.107, 0.072];
pub const LICHEN_GREEN: [f32; 3] = [0.228, 0.221, 0.118];

impl Formation {
    /// Area mean colour of a natural face, without joints and shadows: what the far view shows.
    pub fn mean_rgb(&self) -> [f32; 3] {
        let s = self.share;
        let plain = 1.0 - s.fresh - s.stained - s.varnish - s.lichen_dark - s.lichen_green;
        std::array::from_fn(|k| {
            let rock = plain * self.weathered[k] + s.fresh * self.fresh[k] + s.stained * self.stained[k];
            // coatings lie over matrix and clasts alike
            let bare = plain + s.fresh + s.stained;
            let rock = match self.clasts {
                Some(c) => (1.0 - c.cover) * rock + c.cover * bare * c.rgb[k],
                None => rock,
            };
            rock + s.varnish * VARNISH[k] + s.lichen_dark * LICHEN_DARK[k] + s.lichen_green * LICHEN_GREEN[k]
        })
    }

    /// Mean colour of the rock itself, without varnish and lichen.
    pub fn bare_rgb(&self) -> [f32; 3] {
        let s = self.share;
        let coated = s.varnish + s.lichen_dark + s.lichen_green;
        let clean = Shares { fresh: s.fresh / (1.0 - coated), stained: s.stained / (1.0 - coated), varnish: 0.0, lichen_dark: 0.0, lichen_green: 0.0 };
        Formation { share: clean, ..*self }.mean_rgb()
    }

    /// What is wrong with the row, if anything: every form's test calls this.
    pub fn check(&self) -> Result<(), String> {
        let r = |what: &str, r: Range| if 0.0 <= r.lo && r.lo <= r.mid && r.mid <= r.hi && r.hi > 0.0 { Ok(()) } else { Err(format!("{}: {what} {r:?}", self.name)) };
        let c = |what: &str, c: [f32; 3]| if c.iter().all(|x| (0.01..=0.8).contains(x)) { Ok(()) } else { Err(format!("{}: {what} {c:?}", self.name)) };
        if let Some(b) = self.beds {
            r("beds", b)?;
        }
        for j in self.joints.iter().flatten() {
            r("spacing", j.spacing)?;
            r("open", j.open)?;
            if !(0.0..360.0).contains(&j.dip_az) || !(0.0..=90.0).contains(&j.dip) {
                return Err(format!("{}: joint attitude {j:?}", self.name));
            }
        }
        r("block", self.block)?;
        r("rough", self.rough)?;
        c("fresh", self.fresh)?;
        c("weathered", self.weathered)?;
        c("stained", self.stained)?;
        if let Some(k) = self.clasts {
            r("clast size", k.size)?;
            c("clasts", k.rgb)?;
        }
        let [b, s] = self.block_ratio;
        if !(0.0 < s && s <= b && b <= 1.0) {
            return Err(format!("{}: block ratio {:?}", self.name, self.block_ratio));
        }
        let s = self.share;
        let all = [s.fresh, s.stained, s.varnish, s.lichen_dark, s.lichen_green];
        if all.iter().any(|x| *x < 0.0) || all.iter().sum::<f32>() > 1.0 {
            return Err(format!("{}: shares {s:?}", self.name));
        }
        Ok(())
    }
}
