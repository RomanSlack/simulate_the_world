//! Test root for the form files without a crate build (no cargo, no dependencies):
//! `rustc --edition 2024 -O --test layers/grass/src/forms/standalone.rs`. The crate does not
//! declare this module. The structs repeat `src/species.rs`; the crate build checks the real ones.
#![allow(dead_code)]

mod species {
    #[derive(Clone, Copy, Debug)]
    pub struct Species {
        pub code: &'static str,
        pub name: &'static str,
        pub green: [f32; 3],
        pub green_t: f32,
        pub cured: [f32; 3],
        pub cured_share: f32,
        pub head: [f32; 3],
        pub leaf_m: f32,
        pub culm_m: f32,
        pub width_m: f32,
        pub base_r_m: f32,
        pub lean: [f32; 2],
        pub droop: f32,
        pub crown_r_m: f32,
        pub leaves: u32,
        pub culms: u32,
        pub involute: bool,
        pub head_type: u32,
    }
    #[derive(Clone, Copy, Debug)]
    pub struct Profile {
        pub name: &'static str,
        pub slots: [(&'static str, f32); 4],
        pub density: f32,
        pub ground: [f32; 3],
        pub fill: f32,
    }
}

#[path = "wildrye.rs"]
mod wildrye;
