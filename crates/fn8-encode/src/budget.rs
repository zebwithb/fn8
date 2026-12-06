//! A hard cap on the encoder output, for content that the encoder cannot fit into the bitrate.
//!
//! NVENC VBR keeps the average at the target while it can lower the quality. Content with
//! very fine detail (measured: full-frame random noise at 1600 x 900, 60 fps) reaches the
//! highest quantizer and stays at about 5.9 Mbps for a 4.94 Mbps target. The guard then
//! repeats the last frame instead of a new one until the output is back inside the budget.
//! A repeated frame costs only its refinement, so the stream keeps its frame rate and
//! timestamps; only the picture updates less often.

/// A token bucket in units of bits x fps, so that all arithmetic is exact.
///
/// The bucket holds at most 0.75 s of bits. Thus any window of N seconds of output carries at
/// most the bits of N + 0.75 seconds, plus the packets that are still in the encoder when
/// the guard reacts (FFmpeg nvenc keeps 3 frames in flight by default; fn8 sets
/// `async_depth=4` on AMF). That keeps every
/// clip that the ring buffer cuts inside bitrate x (seconds + 1 s).
#[derive(Clone, Debug)]
pub(crate) struct BudgetGuard {
    fps: i64,
    /// Tokens added per output frame: the bitrate (bits per second x fps / fps).
    per_frame: i64,
    capacity: i64,
    tokens: i64,
}

impl BudgetGuard {
    pub(crate) fn new(bitrate: u32, fps: u32) -> BudgetGuard {
        let per_frame = i64::from(bitrate);
        let capacity = per_frame * i64::from(fps) * 3 / 4;
        BudgetGuard {
            fps: i64::from(fps),
            per_frame,
            capacity,
            tokens: capacity,
        }
    }

    /// True if the output is above the budget: the next frame should be a repeat.
    pub(crate) fn over(&self) -> bool {
        self.tokens < 0
    }

    /// One output frame time passed.
    pub(crate) fn frame_sent(&mut self) {
        self.tokens = (self.tokens + self.per_frame).min(self.capacity);
    }

    /// The encoder produced a packet of `bytes`.
    pub(crate) fn packet(&mut self, bytes: usize) {
        self.tokens -= bytes as i64 * 8 * self.fps;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    const FPS: u32 = 60;

    /// Simulates an encoder with `delay` frames in flight. `cost(new, i)` is the packet size
    /// of frame `i` as a new frame or as a repeat. Returns the packet sizes and the repeats.
    fn simulate(
        bitrate: u32,
        frames: u32,
        delay: usize,
        cost: impl Fn(bool, u32) -> usize,
    ) -> (Vec<usize>, u32) {
        let mut guard = BudgetGuard::new(bitrate, FPS);
        let mut in_flight = VecDeque::new();
        let mut sizes = Vec::new();
        let mut repeats = 0;
        for i in 0..frames {
            let repeat = guard.over();
            repeats += u32::from(repeat);
            in_flight.push_back(cost(!repeat, i));
            guard.frame_sent();
            if in_flight.len() > delay {
                let bytes = in_flight.pop_front().unwrap();
                guard.packet(bytes);
                sizes.push(bytes);
            }
        }
        sizes.extend(in_flight);
        (sizes, repeats)
    }

    /// The largest byte sum of any `seconds` window that starts on a whole second.
    fn worst_window(sizes: &[usize], seconds: usize) -> u64 {
        let frames = seconds * FPS as usize;
        (0..=sizes.len() - frames)
            .step_by(FPS as usize)
            .map(|start| sizes[start..start + frames].iter().map(|&b| b as u64).sum())
            .max()
            .unwrap()
    }

    fn limit(bitrate: u32, seconds: u64) -> u64 {
        u64::from(bitrate) * seconds / 8 + u64::from(bitrate) / 8
    }

    /// Noise P-frames at the highest quantizer measured 12.4 kB on an RTX 4070 at 4.94 Mbps
    /// (5.94 Mbps steady). Keyframes: 8 times that, rounded up. Repeats: 2.5 kB.
    fn noise(new: bool, i: u32) -> usize {
        if i.is_multiple_of(FPS) {
            99_000
        } else if new {
            12_400
        } else {
            2_500
        }
    }

    #[test]
    fn content_at_the_quantizer_floor_stays_inside_the_budget() {
        for delay in [0, 3, 4] {
            let (sizes, repeats) = simulate(4_938_666, 1800, delay, noise);
            let worst = worst_window(&sizes, 30);
            assert!(
                worst <= limit(4_938_666, 30),
                "delay {delay}: {worst} > {}",
                limit(4_938_666, 30)
            );
            assert!(
                repeats > 0 && repeats < 900,
                "delay {delay}: {repeats} repeats"
            );
        }
    }

    #[test]
    fn noise_after_calm_content_stays_inside_the_budget_in_every_window() {
        // 10 s of calm content fill the bucket; then 30 s of noise. Every 30 s window counts,
        // because the ring buffer can cut a clip anywhere.
        let calm = 4_938_666 / 8 / 60 / 4;
        for delay in [0, 3, 4] {
            let (sizes, _) = simulate(4_938_666, 2400, delay, |new, i| {
                if i < 600 { calm } else { noise(new, i) }
            });
            let worst = worst_window(&sizes, 30);
            assert!(
                worst <= limit(4_938_666, 30),
                "delay {delay}: {worst} > {}",
                limit(4_938_666, 30)
            );
        }
    }

    #[test]
    fn content_inside_the_budget_is_never_held() {
        // About 80 % of the budget: a keyframe of 8 frames' budget, then 70 % frames.
        let per_frame = 4_938_666 / 8 / 60;
        let (_, repeats) = simulate(4_938_666, 1800, 4, |_, i| {
            if i.is_multiple_of(FPS) {
                per_frame * 8
            } else {
                per_frame * 7 / 10
            }
        });
        assert_eq!(repeats, 0);
    }

    #[test]
    fn a_short_burst_is_not_held() {
        // Half a second at twice the bitrate after calm content.
        let per_frame = 12_538_666 / 8 / 60;
        let (_, repeats) = simulate(12_538_666, 600, 4, |_, i| {
            if (60..90).contains(&i) {
                per_frame * 2
            } else {
                per_frame / 2
            }
        });
        assert_eq!(repeats, 0);
    }
}
