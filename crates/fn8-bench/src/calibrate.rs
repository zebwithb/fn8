//! The loop-count search of the heavy load.
//!
//! The run renders for 3 s: 10 steps of 0.2 s, then 1 step of 1 s. After each step the loop
//! count is scaled by `measured FPS / target FPS`, limited to a factor from 0.5 to 2 per step.
//! With a frame time of `a + b * loops`, the error shrinks by `a / target frame time` per
//! step, so a GPU-limited load converges in a few short steps. The long last step makes the
//! final count less noisy: a desktop GPU completes frames in bursts, and 0.2 s holds only
//! about 29 frames at 144 FPS.

/// The length of each calibration step in seconds.
pub const STEP_SECONDS: [f64; 11] = [0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 1.0];
/// The whole calibration in seconds.
pub const SECONDS: u64 = 3;
/// The loop count of the first step.
pub const START_LOOPS: u32 = 64;
/// The largest loop count.
pub const MAX_LOOPS: u32 = 1 << 20;

/// Finds the loop count that gives the target frame rate.
#[derive(Clone, Copy, Debug)]
pub struct Calibrator {
    target_fps: f64,
    loops: u32,
}

impl Calibrator {
    /// A calibrator that starts at [`START_LOOPS`].
    pub fn new(target_fps: u32) -> Calibrator {
        Calibrator {
            target_fps: f64::from(target_fps.max(1)),
            loops: START_LOOPS,
        }
    }

    /// The loop count to render with now.
    pub fn loops(&self) -> u32 {
        self.loops
    }

    /// Takes the frame rate of the last step with [`Calibrator::loops`] and returns the next
    /// loop count.
    pub fn update(&mut self, measured_fps: f64) -> u32 {
        if measured_fps.is_finite() && measured_fps > 0.0 {
            let factor = (measured_fps / self.target_fps).clamp(0.5, 2.0);
            let next = (f64::from(self.loops) * factor).round();
            self.loops = next.clamp(1.0, f64::from(MAX_LOOPS)) as u32;
        }
        self.loops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frame rate of a GPU whose frame time is `fixed_ms + per_loop_ms * loops`.
    fn gpu(fixed_ms: f64, per_loop_ms: f64, loops: u32) -> f64 {
        1000.0 / (fixed_ms + per_loop_ms * f64::from(loops))
    }

    #[test]
    fn converges_within_2_percent_of_the_target() {
        for (fixed, per_loop) in [(0.5, 0.01), (1.5, 0.0012), (0.2, 0.0002), (3.0, 0.5)] {
            let mut c = Calibrator::new(144);
            for _ in STEP_SECONDS {
                let fps = gpu(fixed, per_loop, c.loops());
                c.update(fps);
            }
            let fps = gpu(fixed, per_loop, c.loops());
            assert!(
                (fps / 144.0 - 1.0).abs() <= 0.02,
                "fixed {fixed} ms, {per_loop} ms per loop: {fps:.1} FPS at {} loops",
                c.loops()
            );
        }
    }

    #[test]
    fn stays_in_range_and_ignores_bad_samples() {
        let mut c = Calibrator::new(144);
        assert_eq!(c.update(f64::NAN), START_LOOPS);
        assert_eq!(c.update(0.0), START_LOOPS);
        for _ in 0..40 {
            c.update(1.0);
        }
        assert_eq!(c.loops(), 1);
        for _ in 0..40 {
            c.update(1e9);
        }
        assert_eq!(c.loops(), MAX_LOOPS);
    }
}
