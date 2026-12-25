//! Dead wood in each Wasatch forest type, measured: US Forest Inventory and Analysis plots of
//! Utah (USFS FIA DataMart, tables COND_DWM_CALC, DWM_COARSE_WOODY_DEBRIS and TREE, read
//! 2026-12-24), Wasatch counties, reduced by the `scout-understory` lane
//! (`layers/ground-litter/tools/fia_loads.py`; plots per type: 126, 64, 38, 248, 34, 244, 95).

#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub name: &'static str,
    /// Down wood over 7.6 cm per hectare: volume (m3), length (m), pieces.
    pub cwd_m3: f32,
    pub log_m: f32,
    pub logs: f32,
    /// Share of log length in decay classes 1 (fresh) to 5 (a soft mound).
    pub decay: [f32; 5],
    /// Branches of 25 to 76 mm (m3 per hectare).
    pub branch_m3: f32,
    /// Standing dead trees over 12.7 cm per hectare.
    pub snags: f32,
    /// Fallen trees per hectare, their butt diameter at the 10th and 90th percentile (m). Not in
    /// the inventory, which counts pieces: set so the pieces give back the three numbers above
    /// (`tests/inventory.rs`).
    pub fallen: f32,
    pub butt_m: [f32; 2],
    /// Share of the fallen that were thrown with their roots, and that snapped above ground. The
    /// rest rotted off at the ground. Assumed; spruce and fir root shallowly (Alexander 1987,
    /// USDA Agr. Handbook 659), aspen mostly snaps.
    pub thrown: f32,
    pub snapped: f32,
}

pub const LOADS: [Load; 7] = [
    Load { name: "spruce-fir", cwd_m3: 88.7, log_m: 2695., logs: 924., decay: [0.016, 0.138, 0.422, 0.332, 0.092], branch_m3: 12.86, snags: 134., fallen: 321., butt_m: [0.115, 0.317], thrown: 0.35, snapped: 0.35 },
    Load { name: "Douglas-fir", cwd_m3: 61.8, log_m: 1855., logs: 684., decay: [0.015, 0.217, 0.345, 0.360, 0.064], branch_m3: 17.12, snags: 57., fallen: 228., butt_m: [0.116, 0.319], thrown: 0.25, snapped: 0.40 },
    Load { name: "white fir", cwd_m3: 41.8, log_m: 1284., logs: 468., decay: [0.048, 0.220, 0.477, 0.175, 0.080], branch_m3: 11.19, snags: 78., fallen: 164., butt_m: [0.115, 0.317], thrown: 0.25, snapped: 0.45 },
    Load { name: "aspen", cwd_m3: 48.7, log_m: 2321., logs: 852., decay: [0.022, 0.163, 0.468, 0.306, 0.041], branch_m3: 9.31, snags: 81., fallen: 439., butt_m: [0.106, 0.255], thrown: 0.12, snapped: 0.55 },
    Load { name: "cottonwood", cwd_m3: 21.9, log_m: 1013., logs: 381., decay: [0.029, 0.336, 0.509, 0.105, 0.021], branch_m3: 7.13, snags: 8., fallen: 182., butt_m: [0.103, 0.250], thrown: 0.2, snapped: 0.55 },
    Load { name: "Gambel oak", cwd_m3: 2.8, log_m: 239., logs: 106., decay: [0.013, 0.300, 0.385, 0.287, 0.015], branch_m3: 5.92, snags: 29., fallen: 148., butt_m: [0.097, 0.194], thrown: 0.05, snapped: 0.55 },
    Load { name: "bigtooth maple", cwd_m3: 16.4, log_m: 1096., logs: 436., decay: [0.026, 0.126, 0.599, 0.234, 0.015], branch_m3: 8.61, snags: 37., fallen: 288., butt_m: [0.084, 0.198], thrown: 0.1, snapped: 0.55 },
];

/// Coarse wood starts at this diameter (m).
pub const THIN_M: f32 = 0.076;
