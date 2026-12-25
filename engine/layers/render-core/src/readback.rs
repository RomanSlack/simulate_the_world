//! When a GPU readback may be used. The live run takes what has arrived and never waits. A
//! fixed run (stills, benches) takes every copy at one stated age, so the picture does not
//! depend on when the driver delivers it (AGENTS.md rule 3).

use crate::GpuContext;

/// Age in frames at which a fixed run uses a copy. The frame graph has waited for the frame
/// three back before it records the next (`FrameGraph::max_frames_in_flight`), so waiting for
/// that copy adds no stall.
pub const FIXED_AGE: u64 = 3;

/// May a copy recorded in frame `copied` be used in frame `now`? In a fixed run the caller
/// waits for it (`wait`) when it has not arrived.
pub fn due(fixed: bool, copied: u64, now: u64, arrived: bool) -> bool {
    if fixed { now >= copied + FIXED_AGE } else { arrived }
}

/// Waits until `mapping` is false: the copy's map callback has run.
pub fn wait(gpu: &GpuContext, mapping: impl Fn() -> bool) {
    while mapping() {
        if gpu.device.poll(wgpu::PollType::Poll).is_err() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_micros(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frame by frame, the copy a reader uses when each copy takes `delay` frames to arrive.
    fn used(fixed: bool, delay: u64) -> Vec<Option<u64>> {
        (0..12).map(|now| (0..now).rev().find(|&c| due(fixed, c, now, now >= c + delay))).collect()
    }

    #[test]
    fn a_fixed_run_ignores_when_a_copy_arrives() {
        assert_eq!(used(true, 1), used(true, 2));
        assert_eq!(used(true, 1), used(true, 3));
        assert_eq!(used(true, 1)[..5], [None, None, None, Some(0), Some(1)]);
        // The live run takes the newest that is there.
        assert_eq!(used(false, 1)[4], Some(3));
        assert_eq!(used(false, 3)[4], Some(1));
    }
}
