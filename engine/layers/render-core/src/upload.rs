//! Large uploads spread over frames: a cap on the bytes one path may send in a frame.
//!
//! What waits: the rest of the same upload, in order, and its old contents stay in use until
//! the last byte is there. Every frame moves at least one piece, so nothing waits forever.

use std::ops::Range;

/// Bytes one paced path sends per frame at most.
pub const FRAME_BYTES: usize = 1 << 20;

/// [`FRAME_BYTES`], or everything at once with `STW_UPLOAD_PACE=0` (A/B).
pub fn frame_bytes() -> usize {
    static B: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *B.get_or_init(|| if std::env::var("STW_UPLOAD_PACE").as_deref() == Ok("0") { usize::MAX } else { FRAME_BYTES })
}

/// An upload of `len` bytes in progress.
#[derive(Clone, Copy, Debug)]
pub struct Paced {
    len: usize,
    done: usize,
}

impl Paced {
    pub fn new(len: usize) -> Self {
        Self { len, done: 0 }
    }

    /// This frame's bytes, at most `cap` of them (a multiple of 4, as buffer writes need).
    pub fn next(&mut self, cap: usize) -> Range<usize> {
        let end = self.len.min(self.done.saturating_add((cap & !3).max(4)));
        std::mem::replace(&mut self.done, end)..end
    }

    pub fn finished(&self) -> bool {
        self.done == self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_goes_once_and_no_frame_exceeds_the_cap() {
        for (len, cap) in [(44_728_320, FRAME_BYTES), (FRAME_BYTES, FRAME_BYTES), (12, 5), (8, 0), (100, usize::MAX)] {
            let (mut p, mut at, mut frames) = (Paced::new(len), 0, 0);
            while !p.finished() {
                let r = p.next(cap);
                assert_eq!(r.start, at);
                assert!(!r.is_empty() && r.len() <= cap.max(4) && r.start % 4 == 0);
                at = r.end;
                frames += 1;
            }
            assert_eq!(at, len);
            assert_eq!(frames, len.div_ceil((cap & !3).max(4)), "{len} bytes at {cap} a frame");
        }
    }
}
