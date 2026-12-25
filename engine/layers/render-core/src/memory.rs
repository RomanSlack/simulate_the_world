//! GPU memory by layer, from the allocator's own report.
//!
//! Every resource label starts with its layer's name and a dot (`terrain.pages`,
//! `light.sun_vis`), so the first part of the label is the row. The report covers what
//! wgpu allocates: buffers, textures and staging memory. Pipelines, the swapchain and the
//! driver's own memory are on top (compare `nvidia-smi` for the process).

use std::collections::BTreeMap;

/// VRAM working budget of the reference machine, bytes (docs/HARDWARE.md: 12 GB card, about
/// 2 GB left for the driver and the desktop).
pub const BUDGET_BYTES: u64 = 10 << 30;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryReport {
    /// Sum of the live allocations.
    pub allocated: u64,
    /// Memory blocks taken from the driver, free parts included: what the card has lost.
    pub reserved: u64,
    /// Per layer: bytes and allocation count.
    pub layers: BTreeMap<String, (u64, usize)>,
    /// Every allocation, largest first.
    pub items: Vec<(String, u64)>,
}

/// The layer a resource label belongs to.
fn layer(label: &str) -> &str {
    let head = label.split('.').next().unwrap_or("").trim();
    if head.is_empty() || head.contains(' ') || !label.contains('.') { "(unlabelled)" } else { head }
}

impl MemoryReport {
    /// `None` where the backend has no report.
    pub fn new(device: &wgpu::Device) -> Option<Self> {
        let r = device.generate_allocator_report()?;
        Some(Self::from_items(r.total_reserved_bytes, r.allocations.into_iter().map(|a| (a.name, a.size))))
    }

    fn from_items(reserved: u64, items: impl IntoIterator<Item = (String, u64)>) -> Self {
        let mut m = MemoryReport { reserved, ..Default::default() };
        for (name, size) in items {
            let e = m.layers.entry(layer(&name).to_string()).or_default();
            e.0 += size;
            e.1 += 1;
            m.allocated += size;
            m.items.push((name, size));
        }
        m.items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        m
    }

    pub fn over_budget(&self) -> bool {
        self.reserved > BUDGET_BYTES
    }

    /// A table: layers by size, then the `top` largest allocations.
    pub fn table(&self, top: usize) -> String {
        let mb = |b: u64| b as f64 / (1 << 20) as f64;
        let mut s = format!("GPU memory: {:.0} MB allocated, {:.0} MB reserved of {:.0} MB\n", mb(self.allocated), mb(self.reserved), mb(BUDGET_BYTES));
        let mut layers: Vec<_> = self.layers.iter().collect();
        layers.sort_by_key(|(_, v)| std::cmp::Reverse(v.0));
        for (n, (b, k)) in layers {
            s += &format!("  {n:<28} {:9.1} MB  {k:4}\n", mb(*b));
        }
        for (n, b) in self.items.iter().take(top) {
            s += &format!("    {:9.1} MB  {n}\n", mb(*b));
        }
        s
    }
}

/// `STW_VRAM_CUTS=0`: the memory use of before cost-vram, for before and after runs of one binary.
pub fn cuts() -> bool {
    std::env::var("STW_VRAM_CUTS").as_deref() != Ok("0")
}

/// `STW_GPU_MEM_PEAK=N`: a thread that reads the report every 20 ms and prints the table with
/// the N largest allocations each time the reserved memory passes its last printed peak by 5%.
/// Shows what start-up and streaming need on top of the settled frame.
pub fn watch_peak(device: &wgpu::Device) {
    let Some(n) = std::env::var("STW_GPU_MEM_PEAK").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    let (device, t0) = (device.clone(), std::time::Instant::now());
    std::thread::spawn(move || {
        let mut peak = 64 << 20;
        while let Some(r) = device.generate_allocator_report() {
            if r.total_reserved_bytes > peak + peak / 20 {
                peak = r.total_reserved_bytes;
                let m = MemoryReport::from_items(peak, r.allocations.into_iter().map(|a| (a.name, a.size)));
                eprintln!("stw: peak at {:.2} s, {}", t0.elapsed().as_secs_f64(), m.table(n));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_by_layer_and_keeps_every_byte() {
        let it = [("terrain.pages", 100u64), ("terrain.jobs", 20), ("light.sun_vis", 7), ("Staging buffer", 5), ("", 1)];
        let m = MemoryReport::from_items(200, it.map(|(n, b)| (n.to_string(), b)));
        assert_eq!(m.layers["terrain"], (120, 2));
        assert_eq!(m.layers["(unlabelled)"], (6, 2));
        assert_eq!(m.allocated, 133);
        assert_eq!(m.layers.values().map(|v| v.0).sum::<u64>(), m.allocated);
        assert_eq!(m.items[0].0, "terrain.pages");
        assert!(!m.over_budget());
        assert!(MemoryReport::from_items(BUDGET_BYTES + 1, []).over_budget());
    }
}
